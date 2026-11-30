package main

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
)

type repHit struct {
	method string
	path   string
	ctype  string
	beats  []Beat
}

func repAddr(srv *httptest.Server) string {
	return strings.TrimPrefix(srv.URL, "http://")
}

func repPeers(addrs ...string) *Discover {
	d := &Discover{}
	d.peers.Store(&addrs)
	return d
}

func repRecorder(t *testing.T, status int) (*httptest.Server, chan repHit) {
	t.Helper()
	hits := make(chan repHit, 16)
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, req *http.Request) {
		var beats []Beat
		if err := json.NewDecoder(req.Body).Decode(&beats); err != nil {
			t.Errorf("recorder decode: %v", err)
		}
		hits <- repHit{req.Method, req.URL.Path, req.Header.Get("Content-Type"), beats}
		w.WriteHeader(status)
	}))
	t.Cleanup(srv.Close)
	return srv, hits
}

func repWait(t *testing.T, hits chan repHit) repHit {
	t.Helper()
	select {
	case h := <-hits:
		return h
	case <-time.After(2 * time.Second):
		t.Fatal("no request arrived")
		return repHit{}
	}
}

func repNew(d *Discover, s *Store) *Replicator {
	r := NewReplicator(d, s, &http.Client{})
	r.scheme = "http"
	return r
}

func TestForwardSendsOneBeatToEveryPeer(t *testing.T) {
	s, _, priv := srvSetup(t)
	a, hitsA := repRecorder(t, http.StatusNoContent)
	b, hitsB := repRecorder(t, http.StatusNoContent)
	r := repNew(repPeers(repAddr(a), repAddr(b)), s)

	r.Forward(srvBeat(t, priv, "a", 1, `{"x":1}`))

	for _, hits := range []chan repHit{hitsA, hitsB} {
		h := repWait(t, hits)
		if h.method != http.MethodPost || h.path != "/boards" {
			t.Fatalf("got %s %s", h.method, h.path)
		}
		if h.ctype != "application/json" {
			t.Fatalf("content type %q", h.ctype)
		}
		if len(h.beats) != 1 || h.beats[0].Seq != 1 {
			t.Fatalf("beats %+v", h.beats)
		}
	}
}

func TestPushSendsEveryBeatInTheStore(t *testing.T) {
	s, _, priv := srvSetup(t)
	for i := int64(1); i <= 3; i++ {
		s.Put(srvBeat(t, priv, "a", i, `{"x":1}`))
	}
	srv, hits := repRecorder(t, http.StatusNoContent)
	r := repNew(repPeers(repAddr(srv)), s)

	r.push(context.Background(), s.All())

	h := repWait(t, hits)
	if len(h.beats) != 3 {
		t.Fatalf("sent %d beats want 3", len(h.beats))
	}
}

func TestPushWithNoPeersDoesNothing(t *testing.T) {
	s, _, priv := srvSetup(t)
	r := repNew(repPeers(), s)
	r.push(context.Background(), []Beat{srvBeat(t, priv, "a", 1, `{"x":1}`)})
}

func TestPushWithNoBeatsSendsNothing(t *testing.T) {
	s, _, _ := srvSetup(t)
	srv, hits := repRecorder(t, http.StatusNoContent)
	r := repNew(repPeers(repAddr(srv)), s)

	r.push(context.Background(), nil)

	select {
	case <-hits:
		t.Fatal("empty push hit the peer")
	case <-time.After(200 * time.Millisecond):
	}
}

func TestDeadPeerDoesNotBlockTheOthers(t *testing.T) {
	s, _, priv := srvSetup(t)
	dead := httptest.NewServer(http.NotFoundHandler())
	deadAddr := repAddr(dead)
	dead.Close()
	good, hits := repRecorder(t, http.StatusNoContent)
	r := repNew(repPeers(deadAddr, repAddr(good)), s)

	r.push(context.Background(), []Beat{srvBeat(t, priv, "a", 1, `{"x":1}`)})

	if h := repWait(t, hits); len(h.beats) != 1 {
		t.Fatalf("beats %+v", h.beats)
	}
}

func TestPeerAnswering500DoesNotBlockTheOthers(t *testing.T) {
	s, _, priv := srvSetup(t)
	bad, _ := repRecorder(t, http.StatusInternalServerError)
	good, hits := repRecorder(t, http.StatusNoContent)
	r := repNew(repPeers(repAddr(bad), repAddr(good)), s)

	r.push(context.Background(), []Beat{srvBeat(t, priv, "a", 1, `{"x":1}`)})

	if h := repWait(t, hits); len(h.beats) != 1 {
		t.Fatalf("beats %+v", h.beats)
	}
}

func TestRunStopsWhenContextIsCancelled(t *testing.T) {
	s, _, _ := srvSetup(t)
	r := repNew(repPeers(), s)
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan struct{})
	go func() {
		r.Run(ctx)
		close(done)
	}()
	cancel()
	select {
	case <-done:
	case <-time.After(time.Second):
		t.Fatal("Run did not stop")
	}
}

func repBoard(t *testing.T) (*httptest.Server, *Store, chan struct{}, func(string) Beat) {
	t.Helper()
	s, ring, priv := srvSetup(t)
	served := make(chan struct{}, 8)
	h := FromBoards(s, ring, func(Beat) {})
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, req *http.Request) {
		h.ServeHTTP(w, req)
		served <- struct{}{}
	}))
	t.Cleanup(srv.Close)
	mk := func(data string) Beat { return srvBeat(t, priv, "a", 1, data) }
	return srv, s, served, mk
}

func TestForwardedBeatLandsOnAnotherBoard(t *testing.T) {
	srv, boardStore, served, mk := repBoard(t)
	sender, _, _ := srvSetup(t)
	r := repNew(repPeers(repAddr(srv)), sender)

	r.Forward(mk(`{"x":1}`))

	select {
	case <-served:
	case <-time.After(2 * time.Second):
		t.Fatal("board never got the beat")
	}
	if len(boardStore.History("a")) != 1 {
		t.Fatal("beat did not land in the other board")
	}
}

func TestTamperedBeatIsRefusedByTheOtherBoard(t *testing.T) {
	srv, boardStore, served, mk := repBoard(t)
	sender, _, _ := srvSetup(t)
	r := repNew(repPeers(repAddr(srv)), sender)
	b := mk(`{"x":1}`)
	b.Seq = 9

	r.Forward(b)

	select {
	case <-served:
	case <-time.After(2 * time.Second):
		t.Fatal("board never got the beat")
	}
	if len(boardStore.History("a")) != 0 {
		t.Fatal("tampered beat landed")
	}
}
