package cli

import (
	"context"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/pem"
	"flag"
	"math/big"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func selfSigned(t *testing.T, cn string) string {
	t.Helper()
	k, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	tmpl := &x509.Certificate{SerialNumber: big.NewInt(1), Subject: pkix.Name{CommonName: cn}, NotBefore: time.Now(), NotAfter: time.Now().Add(time.Hour), IsCA: true, BasicConstraintsValid: true}
	der, err := x509.CreateCertificate(rand.Reader, tmpl, tmpl, &k.PublicKey, k)
	if err != nil {
		t.Fatal(err)
	}
	return string(pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: der}))
}

func TestDirCAsFollowARenewedChain(t *testing.T) {
	ctx := context.Background()
	dir := t.TempDir()
	write := func(body string) {
		t.Helper()
		if err := os.WriteFile(filepath.Join(dir, "ca.crt"), []byte(body), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	write(selfSigned(t, "intermediate") + selfSigned(t, "root"))
	if err := os.WriteFile(filepath.Join(dir, "notes.txt"), []byte("not a certificate"), 0o600); err != nil {
		t.Fatal(err)
	}
	out := filepath.Join(t.TempDir(), "bundle.crt")
	b, err := NewCABundle(ctx, DirCAs(dir), out)
	if err != nil {
		t.Fatal(err)
	}
	first, _ := os.ReadFile(out)
	if n := strings.Count(string(first), "BEGIN CERTIFICATE"); n != 2 {
		t.Fatalf("want the whole chain from ca.crt and nothing else, got %d certificates", n)
	}
	write(selfSigned(t, "new intermediate") + selfSigned(t, "root") + selfSigned(t, "next root"))
	if err := b.Refresh(ctx); err != nil {
		t.Fatal(err)
	}
	second, _ := os.ReadFile(out)
	if n := strings.Count(string(second), "BEGIN CERTIFICATE"); n != 3 {
		t.Fatalf("a renewed chain must be picked up without a restart, got %d certificates", n)
	}
}

func TestBadOrMissingCAsKeepTheLastGoodBundle(t *testing.T) {
	ctx := context.Background()
	dir := t.TempDir()
	if err := os.WriteFile(filepath.Join(dir, "ca.crt"), []byte(selfSigned(t, "one")), 0o600); err != nil {
		t.Fatal(err)
	}
	b, err := NewCABundle(ctx, DirCAs(dir), "")
	if err != nil {
		t.Fatal(err)
	}
	good := b.Pool()
	if err := os.WriteFile(filepath.Join(dir, "ca.crt"), []byte("garbage"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := b.Refresh(ctx); err == nil {
		t.Fatal("a ca that is not a certificate must be an error")
	}
	if b.Pool() != good {
		t.Fatal("a failed refresh must keep the last good pool")
	}
	if _, err := NewCABundle(ctx, DirCAs(t.TempDir()), ""); err == nil {
		t.Fatal("no ca at all must refuse to start, not trust nothing silently")
	}
}

func TestEveryBinaryCanAddItsOwnFlagsOnTopOfTheCommonOnes(t *testing.T) {
	for _, name := range []string{"role-label", "claim-prefix", "vote-prefix", "observer-selector", "pg-sslmode", "key-dir"} {
		fs := flag.NewFlagSet("t", flag.ContinueOnError)
		Register(fs)
		RegisterCA(fs)
		if fs.Lookup(name) != nil {
			t.Fatalf("the common flags already define -%s, so a binary that adds its own panics at startup", name)
		}
	}
}
