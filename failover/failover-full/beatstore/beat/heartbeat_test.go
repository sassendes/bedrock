package main

import (
	"crypto/ed25519"
	"encoding/json"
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

func signed(t *testing.T, priv ed25519.PrivateKey) Beat {
	t.Helper()
	b := Beat{Writer: "sidecar-1", Seq: 7, Data: json.RawMessage(`{"ok":true}`)}
	if err := b.Sign(priv); err != nil {
		t.Fatal(err)
	}
	return b
}

func TestSignThenVerify(t *testing.T) {
	pub, priv := newKey(t)
	b := signed(t, priv)
	if !b.Verify(pub) {
		t.Fatal("good beat did not verify")
	}
}

func TestTamperFails(t *testing.T) {
	pub, priv := newKey(t)
	cases := map[string]func(*Beat){
		"writer": func(b *Beat) { b.Writer = "sidecar-2" },
		"seq":    func(b *Beat) { b.Seq++ },
		"data":   func(b *Beat) { b.Data = json.RawMessage(`{"ok":false}`) },
		"sig":    func(b *Beat) { b.Sig[0] ^= 1 },
	}
	for name, mutate := range cases {
		t.Run(name, func(t *testing.T) {
			b := signed(t, priv)
			mutate(&b)
			if b.Verify(pub) {
				t.Fatal("tampered beat verified")
			}
		})
	}
}

func TestWrongKeyFails(t *testing.T) {
	_, priv := newKey(t)
	other, _ := newKey(t)
	b := signed(t, priv)
	if b.Verify(other) {
		t.Fatal("beat verified under the wrong key")
	}
}

func TestShortInputsDoNotPanic(t *testing.T) {
	pub, priv := newKey(t)
	b := signed(t, priv)
	if b.Verify(pub[:10]) {
		t.Fatal("short key verified")
	}
	b.Sig = b.Sig[:10]
	if b.Verify(pub) {
		t.Fatal("short sig verified")
	}
	b.Sig = nil
	if b.Verify(pub) {
		t.Fatal("missing sig verified")
	}
}

func TestRelayKeepsSignature(t *testing.T) {
	pub, priv := newKey(t)
	b := Beat{Writer: "sidecar-1", Seq: 9, Data: json.RawMessage("{ \"msg\": \"a < b & c\" }")}
	if err := b.Sign(priv); err != nil {
		t.Fatal(err)
	}
	raw, err := json.Marshal(b)
	if err != nil {
		t.Fatal(err)
	}
	var got Beat
	if err := json.Unmarshal(raw, &got); err != nil {
		t.Fatal(err)
	}
	if !got.Verify(pub) {
		t.Fatal("relayed beat did not verify")
	}
}

func TestNilDataRelay(t *testing.T) {
	pub, priv := newKey(t)
	b := Beat{Writer: "sidecar-1", Seq: 3}
	if err := b.Sign(priv); err != nil {
		t.Fatal(err)
	}
	raw, err := json.Marshal(b)
	if err != nil {
		t.Fatal(err)
	}
	var got Beat
	if err := json.Unmarshal(raw, &got); err != nil {
		t.Fatal(err)
	}
	if !got.Verify(pub) {
		t.Fatal("beat without data did not verify after relay")
	}
}
