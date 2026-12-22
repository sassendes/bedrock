package transport

import (
	"bytes"
	"context"
	"crypto/ecdsa"
	"crypto/ed25519"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/json"
	"encoding/pem"
	"math/big"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/observe"
)

func writePEM(t *testing.T, path, typ string, der []byte) {
	t.Helper()
	if err := os.WriteFile(path, pem.EncodeToMemory(&pem.Block{Type: typ, Bytes: der}), 0o600); err != nil {
		t.Fatal(err)
	}
}

func makeCerts(t *testing.T, dir, name string) (cert, key, ca string) {
	t.Helper()
	caKey, _ := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	caTmpl := &x509.Certificate{SerialNumber: big.NewInt(1), Subject: pkix.Name{CommonName: "test-ca"}, NotBefore: time.Now().Add(-time.Hour), NotAfter: time.Now().Add(time.Hour), IsCA: true, BasicConstraintsValid: true, KeyUsage: x509.KeyUsageCertSign}
	caDER, err := x509.CreateCertificate(rand.Reader, caTmpl, caTmpl, &caKey.PublicKey, caKey)
	if err != nil {
		t.Fatal(err)
	}
	caCert, _ := x509.ParseCertificate(caDER)
	leafKey, _ := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	leafTmpl := &x509.Certificate{SerialNumber: big.NewInt(2), Subject: pkix.Name{CommonName: name}, DNSNames: []string{name}, NotBefore: time.Now().Add(-time.Hour), NotAfter: time.Now().Add(time.Hour), ExtKeyUsage: []x509.ExtKeyUsage{x509.ExtKeyUsageServerAuth, x509.ExtKeyUsageClientAuth}, KeyUsage: x509.KeyUsageDigitalSignature}
	leafDER, err := x509.CreateCertificate(rand.Reader, leafTmpl, caCert, &leafKey.PublicKey, caKey)
	if err != nil {
		t.Fatal(err)
	}
	keyDER, _ := x509.MarshalPKCS8PrivateKey(leafKey)
	cert, key, ca = filepath.Join(dir, "tls.crt"), filepath.Join(dir, "tls.key"), filepath.Join(dir, "ca.crt")
	writePEM(t, cert, "CERTIFICATE", leafDER)
	writePEM(t, key, "PRIVATE KEY", keyDER)
	writePEM(t, ca, "CERTIFICATE", caDER)
	return
}

func upProof(target, nonce string) observe.Proof {
	return observe.Proof{Result: observe.ResultUp, Target: target, Nonce: nonce, EchoNonce: nonce, LSN: "0/1", SystemID: "42", Timeline: 1}
}

func TestExchangeOverMutualTLS(t *testing.T) {
	cert, key, ca := makeCerts(t, t.TempDir(), "bedrock-observer")
	serverTLS, clientTLS, _, err := LoadTLS(cert, key, ca, "bedrock-observer")
	if err != nil {
		t.Fatal(err)
	}
	names := []string{"a", "b", "c"}
	keys := observe.Keyring{}
	priv := map[string]ed25519.PrivateKey{}
	for _, n := range names {
		pub, p, _ := ed25519.GenerateKey(rand.Reader)
		keys[n], priv[n] = pub, p
	}
	addrs := map[string]string{}
	nodes := map[string]*observe.Node{}
	trans := map[string]*HTTP{}
	for _, n := range names {
		tr := NewHTTP(clientTLS, 2*time.Second)
		var peers []string
		for _, m := range names {
			if m != n {
				peers = append(peers, m)
			}
		}
		prober := observe.ProberFunc(func(_ context.Context, target, nonce string) observe.Proof { return upProof(target, nonce) })
		node := observe.NewNode(n, priv[n], keys, peers, tr, prober, 2)
		srv := httptest.NewUnstartedServer(NewHandler(node, 16, 1<<20, 5*time.Second))
		srv.TLS = serverTLS
		srv.StartTLS()
		t.Cleanup(srv.Close)
		addrs[n] = strings.TrimPrefix(srv.URL, "https://")
		nodes[n], trans[n] = node, tr
	}
	for _, tr := range trans {
		tr.SetAddrs(addrs)
	}
	answers, err := nodes["a"].Ask(context.Background(), "cluster-1/cluster-1", 3*time.Second)
	if err != nil {
		t.Fatal(err)
	}
	if len(answers) != 2 {
		t.Fatalf("got %d answers over mtls, want 2", len(answers))
	}
	if j := observe.Judge("42", answers); j.Verdict != observe.VerdictOwnPathBroken {
		t.Fatalf("verdict %s", j.Verdict)
	}
}

func TestClientWithoutCertificateIsRefused(t *testing.T) {
	cert, key, ca := makeCerts(t, t.TempDir(), "bedrock-observer")
	serverTLS, clientTLS, _, err := LoadTLS(cert, key, ca, "bedrock-observer")
	if err != nil {
		t.Fatal(err)
	}
	srv := httptest.NewUnstartedServer(NewHandler(observe.NewNode("x", nil, nil, nil, nil, nil, 1), 1, 1024, time.Second))
	srv.TLS = serverTLS
	srv.StartTLS()
	defer srv.Close()
	bare := clientTLS.Clone()
	bare.Certificates = nil
	bare.GetClientCertificate = nil
	tr := NewHTTP(bare, time.Second)
	tr.SetAddrs(map[string]string{"x": strings.TrimPrefix(srv.URL, "https://")})
	if err := tr.Send(context.Background(), "me", "x", observe.Envelope{Request: &observe.Request{ID: "1"}}); err == nil {
		t.Fatal("a client without a certificate got through")
	}
}

func TestHandlerRejectsJunk(t *testing.T) {
	h := NewHandler(observe.NewNode("x", nil, nil, nil, nil, nil, 1), 1, 64, time.Second)
	for _, body := range []string{"{}", "not json", `{"request":{},"answer":{}}`, strings.Repeat("x", 200)} {
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest(http.MethodPost, Path, strings.NewReader(body)))
		if rec.Code == http.StatusAccepted {
			t.Fatalf("accepted %q", body)
		}
	}
}

func TestRenewedCertificateIsServedWithoutARestart(t *testing.T) {
	dir := t.TempDir()
	cert, key, _ := makeCerts(t, dir, "bedrock-observer")
	kp, err := NewKeypair(cert, key, 0)
	if err != nil {
		t.Fatal(err)
	}
	if kp.Expiry().IsZero() {
		t.Fatal("the loaded certificate has no expiry")
	}
	first := kp.current().Leaf.Raw
	makeCerts(t, dir, "bedrock-observer")
	renewed := kp.current().Leaf.Raw
	if string(renewed) == string(first) {
		t.Fatal("a rewritten pair must be picked up on the next use")
	}
	if err := os.WriteFile(key, []byte("half written"), 0o600); err != nil {
		t.Fatal(err)
	}
	if string(kp.current().Leaf.Raw) != string(renewed) {
		t.Fatal("a pair that does not load must keep the last good one")
	}
}

// slowPeer stands in for the network: it records whether the context was still alive when the peer was reached.
type slowPeer struct {
	delay     time.Duration
	forwarded chan error
}

func (s *slowPeer) Send(ctx context.Context, _, _ string, env observe.Envelope) error {
	if env.Request == nil {
		return nil
	}
	select {
	case <-time.After(s.delay):
	case <-ctx.Done():
	}
	s.forwarded <- ctx.Err()
	return ctx.Err()
}

func TestAForwardOutlivesTheProbe(t *testing.T) {
	pub, priv, _ := ed25519.GenerateKey(rand.Reader)
	_, own, _ := ed25519.GenerateKey(rand.Reader)
	peer := &slowPeer{delay: 200 * time.Millisecond, forwarded: make(chan error, 1)}
	asker := &capture{sent: make(chan observe.Envelope, 1)}
	a := observe.NewNode("a", priv, observe.Keyring{"a": pub}, []string{"b"}, asker, nil, 2)
	go a.Ask(context.Background(), "cluster-1/cluster-1", 50*time.Millisecond)
	quick := observe.ProberFunc(func(_ context.Context, target, nonce string) observe.Proof { return upProof(target, nonce) })
	h := NewHandler(observe.NewNode("b", own, observe.Keyring{"a": pub}, []string{"a", "c"}, peer, quick, 2), 1, 1<<20, 5*time.Second)
	body, err := json.Marshal(<-asker.sent)
	if err != nil {
		t.Fatal(err)
	}
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(http.MethodPost, Path, bytes.NewReader(body)))
	if rec.Code != http.StatusAccepted {
		t.Fatalf("status %d", rec.Code)
	}
	if err := <-peer.forwarded; err != nil {
		t.Fatalf("the forward to c was cut off: %v", err)
	}
}

type capture struct{ sent chan observe.Envelope }

func (c *capture) Send(_ context.Context, _, _ string, env observe.Envelope) error {
	c.sent <- env
	return nil
}
