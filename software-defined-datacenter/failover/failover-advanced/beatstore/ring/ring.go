package ring

import (
	"crypto/ed25519"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"os"
	"sync/atomic"
)

type Ring struct {
	path string
	keys atomic.Pointer[map[string]ed25519.PublicKey]
}

func NewRing(path string) (*Ring, error) {
	r := &Ring{path: path}
	if err := r.Reload(); err != nil {
		return nil, err
	}
	return r, nil
}

func (r *Ring) Reload() error {
	raw, err := os.ReadFile(r.path)
	if err != nil {
		return err
	}
	var enc map[string]string
	if err := json.Unmarshal(raw, &enc); err != nil {
		return err
	}
	keys := make(map[string]ed25519.PublicKey, len(enc))
	for name, s := range enc {
		b, err := base64.StdEncoding.DecodeString(s)
		if err != nil {
			return fmt.Errorf("key %q: %w", name, err)
		}
		if len(b) != ed25519.PublicKeySize {
			return fmt.Errorf("key %q has %d bytes want %d", name, len(b), ed25519.PublicKeySize)
		}
		keys[name] = ed25519.PublicKey(b)
	}
	r.keys.Store(&keys)
	return nil
}

func (r *Ring) Key(name string) (ed25519.PublicKey, bool) {
	k := r.keys.Load()
	if k == nil {
		return nil, false
	}
	pub, ok := (*k)[name]
	return pub, ok
}
