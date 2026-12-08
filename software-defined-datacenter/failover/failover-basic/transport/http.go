package transport

import (
	"bytes"
	"context"
	"crypto/sha256"
	"crypto/tls"
	"crypto/x509"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"sync"
	"time"

	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/observe"
)

const Path = "/exchange"

// HTTP carries envelopes over mutual TLS. TLS only proves a caller is one of the observers;
// who said what is proven by the ed25519 signatures inside the envelope.
type HTTP struct {
	client *http.Client
	mu     sync.RWMutex
	addrs  map[string]string
}

func NewHTTP(clientTLS *tls.Config, timeout time.Duration) *HTTP {
	return &HTTP{
		client: &http.Client{Timeout: timeout, Transport: &http.Transport{TLSClientConfig: clientTLS, MaxIdleConnsPerHost: 2}},
		addrs:  map[string]string{},
	}
}

func (h *HTTP) SetAddrs(addrs map[string]string) {
	h.mu.Lock()
	defer h.mu.Unlock()
	h.addrs = addrs
}

func (h *HTTP) Send(ctx context.Context, _, to string, env observe.Envelope) error {
	h.mu.RLock()
	addr, ok := h.addrs[to]
	h.mu.RUnlock()
	if !ok {
		return fmt.Errorf("no address for %s", to)
	}
	body, err := json.Marshal(env)
	if err != nil {
		return err
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, "https://"+addr+Path, bytes.NewReader(body))
	if err != nil {
		return err
	}
	req.Header.Set("Content-Type", "application/json")
	resp, err := h.client.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	_, _ = io.Copy(io.Discard, resp.Body)
	if resp.StatusCode != http.StatusAccepted {
		return fmt.Errorf("%s answered %s", to, resp.Status)
	}
	return nil
}

type Handled interface {
	Handle(context.Context, observe.Envelope)
}

type Handler struct {
	node    Handled
	slots   chan struct{}
	maxBody int64
	timeout time.Duration
}

func NewHandler(node Handled, inflight int, maxBody int64, timeout time.Duration) *Handler {
	return &Handler{node: node, slots: make(chan struct{}, inflight), maxBody: maxBody, timeout: timeout}
}

func (h *Handler) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost || r.URL.Path != Path {
		http.Error(w, "not found", http.StatusNotFound)
		return
	}
	var env observe.Envelope
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, h.maxBody)).Decode(&env); err != nil {
		http.Error(w, "bad envelope", http.StatusBadRequest)
		return
	}
	if (env.Request == nil) == (env.Answer == nil) {
		http.Error(w, "exactly one of request or answer", http.StatusBadRequest)
		return
	}
	select {
	case h.slots <- struct{}{}:
	default:
		http.Error(w, "busy", http.StatusServiceUnavailable)
		return
	}
	w.WriteHeader(http.StatusAccepted)
	go func() {
		defer func() { <-h.slots }()
		ctx, cancel := context.WithTimeout(context.Background(), h.timeout)
		defer cancel()
		h.node.Handle(ctx, env)
	}()
}

// Keypair serves the exchange certificate from files the CSI driver rewrites on every rotation. A changed pair
// is loaded on the next handshake after recheck has passed, and a pair that does not load keeps the last good one.
type Keypair struct {
	certFile, keyFile string
	recheck           time.Duration
	mu                sync.Mutex
	cert              *tls.Certificate
	sum               [32]byte
	checked           time.Time
}

func NewKeypair(certFile, keyFile string, recheck time.Duration) (*Keypair, error) {
	k := &Keypair{certFile: certFile, keyFile: keyFile, recheck: recheck}
	if err := k.reload(); err != nil {
		return nil, err
	}
	k.checked = time.Now()
	return k, nil
}

func (k *Keypair) reload() error {
	certPEM, err := os.ReadFile(k.certFile)
	if err != nil {
		return fmt.Errorf("read certificate: %w", err)
	}
	keyPEM, err := os.ReadFile(k.keyFile)
	if err != nil {
		return fmt.Errorf("read key: %w", err)
	}
	h := sha256.New()
	h.Write(certPEM)
	h.Write(keyPEM)
	var sum [32]byte
	copy(sum[:], h.Sum(nil))
	if k.cert != nil && sum == k.sum {
		return nil
	}
	cert, err := tls.X509KeyPair(certPEM, keyPEM)
	if err != nil {
		return fmt.Errorf("load keypair: %w", err)
	}
	k.cert, k.sum = &cert, sum
	return nil
}

func (k *Keypair) current() *tls.Certificate {
	k.mu.Lock()
	defer k.mu.Unlock()
	if time.Since(k.checked) >= k.recheck {
		k.checked = time.Now()
		_ = k.reload()
	}
	return k.cert
}

// Expiry is when the certificate in use runs out.
func (k *Keypair) Expiry() time.Time {
	if c := k.current(); c != nil && c.Leaf != nil {
		return c.Leaf.NotAfter
	}
	return time.Time{}
}

func LoadTLS(certFile, keyFile, caFile, serverName string) (server, client *tls.Config, kp *Keypair, err error) {
	kp, err = NewKeypair(certFile, keyFile, 10*time.Second)
	if err != nil {
		return nil, nil, nil, err
	}
	caPEM, err := os.ReadFile(caFile)
	if err != nil {
		return nil, nil, nil, fmt.Errorf("read ca: %w", err)
	}
	pool := x509.NewCertPool()
	if !pool.AppendCertsFromPEM(caPEM) {
		return nil, nil, nil, errors.New("ca file holds no certificate")
	}
	server = &tls.Config{
		MinVersion:     tls.VersionTLS13,
		GetCertificate: func(*tls.ClientHelloInfo) (*tls.Certificate, error) { return kp.current(), nil },
		ClientCAs:      pool,
		ClientAuth:     tls.RequireAndVerifyClientCert,
	}
	client = &tls.Config{
		MinVersion:           tls.VersionTLS13,
		GetClientCertificate: func(*tls.CertificateRequestInfo) (*tls.Certificate, error) { return kp.current(), nil },
		RootCAs:              pool,
		ServerName:           serverName,
	}
	return server, client, kp, nil
}
