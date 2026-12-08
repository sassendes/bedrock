package replication

import (
	"context"
	"crypto/ed25519"
	"crypto/rand"
	"encoding/base64"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/beat"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/ring"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/server"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/store"
)

type repHit struct {
	method string
	path   string
	ctype  string
	beats  []beat.Beat
}

func repAddr(srv *httptest.Server) string {
	return strings.TrimPrefix(srv.URL, "http://")
}

type repFakePeers []string

func (p repFakePeers) Peers() []string { return p }

func repPeers(addrs ...string) PeerSource {
	return repFakePeers(addrs)
}

func repSetup(t *testing.T) (*store.Store, *ring.Ring, ed25519.PrivateKey) {
	t.Helper()
	pub, priv, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	keys := map[string]string{"a": base64.StdEncoding.EncodeToString(pub)}
	raw, err := json.Marshal(keys)
	if err != nil {
		t.Fatal(err)
	}
	path := filepath.Join(t.TempDir(), "ring.json")
	if err := os.WriteFile(path, raw, 0o600); err != nil {
		t.Fatal(err)
	}
	rg, err := ring.NewRing(path)
	if err != nil {
		t.Fatal(err)
	}
	return store.NewStore(), rg, priv
}

func repBeat(t *testing.T, priv ed25519.PrivateKey, writer string, seq int64, data string) beat.Beat {
	t.Helper()
	b := beat.Beat{Writer: writer, Seq: seq, Data: json.RawMessage(data)}
	if err := b.Sign(priv); err != nil {
		t.Fatal(err)
	}
	return b
}

func repRecorder(t *testing.T, status int) (*httptest.Server, chan repHit) {
	t.Helper()
	hits := make(chan repHit, 16)
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, req *http.Request) {
		var beats []beat.Beat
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

func repNew(d PeerSource, s BeatSource) *Replicator {
	r := NewReplicator(d, s, &http.Client{})
	r.scheme = "http"
	return r
}

func TestForwardSendsOneBeatToEveryPeer(t *testing.T) {
	s, _, priv := repSetup(t)
	a, hitsA := repRecorder(t, http.StatusNoContent)
	b, hitsB := repRecorder(t, http.StatusNoContent)
	r := repNew(repPeers(repAddr(a), repAddr(b)), s)

	r.Forward(repBeat(t, priv, "a", 1, `{"x":1}`))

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
	s, _, priv := repSetup(t)
	for i := int64(1); i <= 3; i++ {
		s.Put(repBeat(t, priv, "a", i, `{"x":1}`))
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
	s, _, priv := repSetup(t)
	r := repNew(repPeers(), s)
	r.push(context.Background(), []beat.Beat{repBeat(t, priv, "a", 1, `{"x":1}`)})
}

func TestPushWithNoBeatsSendsNothing(t *testing.T) {
	s, _, _ := repSetup(t)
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
	s, _, priv := repSetup(t)
	dead := httptest.NewServer(http.NotFoundHandler())
	deadAddr := repAddr(dead)
	dead.Close()
	good, hits := repRecorder(t, http.StatusNoContent)
	r := repNew(repPeers(deadAddr, repAddr(good)), s)

	r.push(context.Background(), []beat.Beat{repBeat(t, priv, "a", 1, `{"x":1}`)})

	if h := repWait(t, hits); len(h.beats) != 1 {
		t.Fatalf("beats %+v", h.beats)
	}
}

func TestPeerAnswering500DoesNotBlockTheOthers(t *testing.T) {
	s, _, priv := repSetup(t)
	bad, _ := repRecorder(t, http.StatusInternalServerError)
	good, hits := repRecorder(t, http.StatusNoContent)
	r := repNew(repPeers(repAddr(bad), repAddr(good)), s)

	r.push(context.Background(), []beat.Beat{repBeat(t, priv, "a", 1, `{"x":1}`)})

	if h := repWait(t, hits); len(h.beats) != 1 {
		t.Fatalf("beats %+v", h.beats)
	}
}

func TestRunStopsWhenContextIsCancelled(t *testing.T) {
	s, _, _ := repSetup(t)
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

func repBoard(t *testing.T) (*httptest.Server, *store.Store, chan struct{}, func(string) beat.Beat) {
	t.Helper()
	s, rg, priv := repSetup(t)
	served := make(chan struct{}, 8)
	h := server.FromBoards(s, rg, func(beat.Beat) {})
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, req *http.Request) {
		h.ServeHTTP(w, req)
		served <- struct{}{}
	}))
	t.Cleanup(srv.Close)
	mk := func(data string) beat.Beat { return repBeat(t, priv, "a", 1, data) }
	return srv, s, served, mk
}

func TestForwardedBeatLandsOnAnotherBoard(t *testing.T) {
	srv, boardStore, served, mk := repBoard(t)
	sender, _, _ := repSetup(t)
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
	sender, _, _ := repSetup(t)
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
