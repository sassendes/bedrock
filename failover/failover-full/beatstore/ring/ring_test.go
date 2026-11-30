package ring

import (
	"crypto/ed25519"
	"encoding/base64"
	"encoding/json"
	"os"
	"path/filepath"
	"testing"
)

func newKey(t *testing.T) (ed25519.PublicKey, ed25519.PrivateKey) {
	t.Helper()
	pub, priv, err := ed25519.GenerateKey(nil)
	if err != nil {
		t.Fatal(err)
	}
	return pub, priv
}

func writeRing(t *testing.T, path string, m map[string]string) {
	t.Helper()
	raw, err := json.Marshal(m)
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, raw, 0o600); err != nil {
		t.Fatal(err)
	}
}

func b64(pub ed25519.PublicKey) string {
	return base64.StdEncoding.EncodeToString(pub)
}

func TestRingLoadsKeys(t *testing.T) {
	pub, _ := newKey(t)
	path := filepath.Join(t.TempDir(), "ring.json")
	writeRing(t, path, map[string]string{"sidecar-1": b64(pub)})
	r, err := NewRing(path)
	if err != nil {
		t.Fatal(err)
	}
	got, ok := r.Key("sidecar-1")
	if !ok || !got.Equal(pub) {
		t.Fatal("key not found or not the same")
	}
}

func TestRingUnknownName(t *testing.T) {
	pub, _ := newKey(t)
	path := filepath.Join(t.TempDir(), "ring.json")
	writeRing(t, path, map[string]string{"sidecar-1": b64(pub)})
	r, err := NewRing(path)
	if err != nil {
		t.Fatal(err)
	}
	if _, ok := r.Key("sidecar-2"); ok {
		t.Fatal("unknown writer should not have a key")
	}
}

func TestRingRejectsShortKey(t *testing.T) {
	path := filepath.Join(t.TempDir(), "ring.json")
	writeRing(t, path, map[string]string{"sidecar-1": base64.StdEncoding.EncodeToString(make([]byte, 10))})
	if _, err := NewRing(path); err == nil {
		t.Fatal("short key was accepted")
	}
}

func TestRingRejectsBadBase64(t *testing.T) {
	path := filepath.Join(t.TempDir(), "ring.json")
	writeRing(t, path, map[string]string{"sidecar-1": "not base64!!"})
	if _, err := NewRing(path); err == nil {
		t.Fatal("bad base64 was accepted")
	}
}

func TestRingMissingFile(t *testing.T) {
	if _, err := NewRing(filepath.Join(t.TempDir(), "nope.json")); err == nil {
		t.Fatal("missing file was accepted")
	}
}

func TestFailedReloadKeepsOldRing(t *testing.T) {
	pub, _ := newKey(t)
	path := filepath.Join(t.TempDir(), "ring.json")
	writeRing(t, path, map[string]string{"sidecar-1": b64(pub)})
	r, err := NewRing(path)
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte("{broken"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := r.Reload(); err == nil {
		t.Fatal("broken file reloaded without error")
	}
	if _, ok := r.Key("sidecar-1"); !ok {
		t.Fatal("old ring was lost after a failed reload")
	}
}

func TestReloadPicksUpNewKey(t *testing.T) {
	pub1, _ := newKey(t)
	pub2, _ := newKey(t)
	path := filepath.Join(t.TempDir(), "ring.json")
	writeRing(t, path, map[string]string{"sidecar-1": b64(pub1)})
	r, err := NewRing(path)
	if err != nil {
		t.Fatal(err)
	}
	writeRing(t, path, map[string]string{"sidecar-1": b64(pub2)})
	if err := r.Reload(); err != nil {
		t.Fatal(err)
	}
	got, _ := r.Key("sidecar-1")
	if !got.Equal(pub2) {
		t.Fatal("reload did not pick up the new key")
	}
}
