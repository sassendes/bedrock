package server

import (
	"bytes"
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

	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/beat"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/ring"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/store"
)

func srvSetup(t *testing.T) (*store.Store, *ring.Ring, ed25519.PrivateKey) {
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
	r, err := ring.NewRing(path)
	if err != nil {
		t.Fatal(err)
	}
	return store.NewStore(), r, priv
}

func srvBeat(t *testing.T, priv ed25519.PrivateKey, writer string, seq int64, data string) beat.Beat {
	t.Helper()
	b := beat.Beat{Writer: writer, Seq: seq, Data: json.RawMessage(data)}
	if err := b.Sign(priv); err != nil {
		t.Fatal(err)
	}
	return b
}

func srvPost(h http.Handler, body any) *httptest.ResponseRecorder {
	raw, _ := json.Marshal(body)
	req := httptest.NewRequest(http.MethodPost, "/", bytes.NewReader(raw))
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, req)
	return rec
}

func srvCounter() (func(beat.Beat), *int) {
	n := 0
	return func(beat.Beat) { n++ }, &n
}

func TestFromWritersAcceptsSignedBeat(t *testing.T) {
	s, r, priv := srvSetup(t)
	fwd, n := srvCounter()
	rec := srvPost(FromWriters(s, r, fwd), []beat.Beat{srvBeat(t, priv, "a", 1, `{"x":1}`)})
	if rec.Code != http.StatusNoContent {
		t.Fatalf("code %d", rec.Code)
	}
	if len(s.History("a")) != 1 {
		t.Fatal("beat not stored")
	}
	if *n != 1 {
		t.Fatalf("forwarded %d want 1", *n)
	}
}

func TestFromBoardsAcceptsSignedBeat(t *testing.T) {
	s, r, priv := srvSetup(t)
	fwd, n := srvCounter()
	rec := srvPost(FromBoards(s, r, fwd), []beat.Beat{srvBeat(t, priv, "a", 1, `{"x":1}`)})
	if rec.Code != http.StatusNoContent || len(s.History("a")) != 1 || *n != 1 {
		t.Fatalf("code %d stored %d forwarded %d", rec.Code, len(s.History("a")), *n)
	}
}

func TestBadSignatureIsDropped(t *testing.T) {
	s, r, priv := srvSetup(t)
	fwd, n := srvCounter()
	b := srvBeat(t, priv, "a", 1, `{"x":1}`)
	b.Seq = 2
	rec := srvPost(FromWriters(s, r, fwd), []beat.Beat{b})
	if rec.Code != http.StatusNoContent {
		t.Fatalf("code %d", rec.Code)
	}
	if len(s.History("a")) != 0 || *n != 0 {
		t.Fatal("tampered beat got in")
	}
}

func TestUnknownWriterIsDropped(t *testing.T) {
	s, r, priv := srvSetup(t)
	fwd, n := srvCounter()
	srvPost(FromWriters(s, r, fwd), []beat.Beat{srvBeat(t, priv, "ghost", 1, `{"x":1}`)})
	if len(s.History("ghost")) != 0 || *n != 0 {
		t.Fatal("unknown writer got in")
	}
}

func TestMixedBatchKeepsOnlyTheGoodOnes(t *testing.T) {
	s, r, priv := srvSetup(t)
	fwd, n := srvCounter()
	good := srvBeat(t, priv, "a", 1, `{"x":1}`)
	bad := srvBeat(t, priv, "a", 2, `{"x":1}`)
	bad.Seq = 3
	srvPost(FromBoards(s, r, fwd), []beat.Beat{good, bad})
	h := s.History("a")
	if len(h) != 1 || h[0].Beat.Seq != 1 || *n != 1 {
		t.Fatalf("stored %d forwarded %d", len(h), *n)
	}
}

func TestDuplicateIsNotForwardedTwice(t *testing.T) {
	s, r, priv := srvSetup(t)
	fwd, n := srvCounter()
	h := FromBoards(s, r, fwd)
	b := srvBeat(t, priv, "a", 1, `{"x":1}`)
	srvPost(h, []beat.Beat{b})
	srvPost(h, []beat.Beat{b})
	if *n != 1 {
		t.Fatalf("forwarded %d want 1", *n)
	}
}

func TestReceiveOnlyTakesPost(t *testing.T) {
	s, r, _ := srvSetup(t)
	fwd, _ := srvCounter()
	req := httptest.NewRequest(http.MethodGet, "/", nil)
	rec := httptest.NewRecorder()
	FromWriters(s, r, fwd).ServeHTTP(rec, req)
	if rec.Code != http.StatusNotFound {
		t.Fatalf("code %d", rec.Code)
	}
}

func TestGarbageBodyIs400(t *testing.T) {
	s, r, _ := srvSetup(t)
	fwd, _ := srvCounter()
	req := httptest.NewRequest(http.MethodPost, "/", strings.NewReader("not json"))
	rec := httptest.NewRecorder()
	FromWriters(s, r, fwd).ServeHTTP(rec, req)
	if rec.Code != http.StatusBadRequest {
		t.Fatalf("code %d", rec.Code)
	}
}

func TestUnknownFieldIs400(t *testing.T) {
	s, r, _ := srvSetup(t)
	fwd, _ := srvCounter()
	body := `[{"writer":"a","seq":1,"extra":true}]`
	req := httptest.NewRequest(http.MethodPost, "/", strings.NewReader(body))
	rec := httptest.NewRecorder()
	FromWriters(s, r, fwd).ServeHTTP(rec, req)
	if rec.Code != http.StatusBadRequest {
		t.Fatalf("code %d", rec.Code)
	}
}

func TestWriterCapIsSmallerThanBoardCap(t *testing.T) {
	s, r, priv := srvSetup(t)
	fwd, _ := srvCounter()
	big := `"` + strings.Repeat("a", writerCap+1024) + `"`
	beats := []beat.Beat{srvBeat(t, priv, "a", 1, big)}

	rec := srvPost(FromWriters(s, r, fwd), beats)
	if rec.Code != http.StatusBadRequest {
		t.Fatalf("writers code %d want 400", rec.Code)
	}
	if len(s.History("a")) != 0 {
		t.Fatal("oversized writer body got stored")
	}

	rec = srvPost(FromBoards(s, r, fwd), beats)
	if rec.Code != http.StatusNoContent || len(s.History("a")) != 1 {
		t.Fatalf("boards code %d stored %d", rec.Code, len(s.History("a")))
	}
}

func TestGiveBeatsReturnsHistory(t *testing.T) {
	s, _, priv := srvSetup(t)
	s.Put(srvBeat(t, priv, "a", 1, `{"x":1}`))
	s.Put(srvBeat(t, priv, "a", 2, `{"x":2}`))
	req := httptest.NewRequest(http.MethodGet, "/?writer=a", nil)
	rec := httptest.NewRecorder()
	GiveBeats(s).ServeHTTP(rec, req)
	if rec.Code != http.StatusOK {
		t.Fatalf("code %d", rec.Code)
	}
	var got []store.Entry
	if err := json.Unmarshal(rec.Body.Bytes(), &got); err != nil {
		t.Fatal(err)
	}
	if len(got) != 2 || got[0].Beat.Seq != 1 || got[1].Beat.Seq != 2 {
		t.Fatalf("got %+v", got)
	}
}

func TestGiveBeatsNeedsWriterAndGet(t *testing.T) {
	s, _, _ := srvSetup(t)
	h := GiveBeats(s)

	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(http.MethodGet, "/", nil))
	if rec.Code != http.StatusNotFound {
		t.Fatalf("no writer code %d", rec.Code)
	}

	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(http.MethodPost, "/?writer=a", nil))
	if rec.Code != http.StatusNotFound {
		t.Fatalf("post code %d", rec.Code)
	}
}
