package main

import (
	"context"
	"crypto/tls"
	"crypto/x509"
	"errors"
	"fmt"
	"log"
	"net"
	"net/http"
	"os"
	"os/signal"
	"strings"
	"sync"
	"syscall"
	"time"

	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/discovery"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/replication"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/ring"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/server"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/store"
)

func main() {
	if err := run(); err != nil {
		log.Fatal(err)
	}
}

func run() error {
	var missing []string
	need := func(key string) string {
		v := os.Getenv(key)
		if v == "" {
			missing = append(missing, key)
		}
		return v
	}
	name := need("SERVICE_NAME")
	self := need("POD_IP")
	ringPath := need("RING_PATH")
	certFile := need("CERT_FILE")
	keyFile := need("KEY_FILE")
	boardCA := need("BOARD_CA_FILE")
	componentCA := need("COMPONENT_CA_FILE")
	if len(missing) > 0 {
		return fmt.Errorf("missing env: %s", strings.Join(missing, " "))
	}
	boardPort := envOr("BOARD_PORT", "8443")
	componentPort := envOr("COMPONENT_PORT", "8444")
	healthPort := envOr("HEALTH_PORT", "9090")

	cert, err := tls.LoadX509KeyPair(certFile, keyFile)
	if err != nil {
		return err
	}
	boardPool, err := loadPool(boardCA)
	if err != nil {
		return err
	}
	componentPool, err := loadPool(componentCA)
	if err != nil {
		return err
	}
	keys, err := ring.NewRing(ringPath)
	if err != nil {
		return err
	}

	st := store.NewStore()
	disc := discovery.NewDiscover(name, boardPort, self, 10*time.Second)
	client := &http.Client{Transport: &http.Transport{TLSClientConfig: &tls.Config{
		MinVersion:   tls.VersionTLS13,
		Certificates: []tls.Certificate{cert},
		RootCAs:      boardPool,
		ServerName:   name,
	}}}
	rep := replication.NewReplicator(disc, st, client)

	componentMux := http.NewServeMux()
	componentMux.Handle("/beats", server.FromWriters(st, keys, rep.Forward))
	componentMux.Handle("/history", server.GiveBeats(st))
	boardMux := http.NewServeMux()
	boardMux.Handle("/boards", server.FromBoards(st, keys, rep.Forward))

	healthMux := http.NewServeMux()
	healthMux.HandleFunc("/healthz", func(w http.ResponseWriter, _ *http.Request) {
		w.WriteHeader(http.StatusOK)
	})
	health := &http.Server{
		Addr:              net.JoinHostPort("", healthPort),
		Handler:           healthMux,
		ReadHeaderTimeout: 5 * time.Second,
	}

	servers := []*http.Server{
		newServer(net.JoinHostPort("", componentPort), componentMux, cert, componentPool),
		newServer(net.JoinHostPort("", boardPort), boardMux, cert, boardPool),
	}

	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer stop()

	var wg sync.WaitGroup
	wg.Add(2)
	go func() { defer wg.Done(); disc.Run(ctx) }()
	go func() { defer wg.Done(); rep.Run(ctx) }()

	failed := make(chan error, len(servers)+1)
	go func() {
		if err := health.ListenAndServe(); !errors.Is(err, http.ErrServerClosed) {
			failed <- err
		}
	}()
	for _, srv := range servers {
		go func(srv *http.Server) {
			if err := srv.ListenAndServeTLS("", ""); !errors.Is(err, http.ErrServerClosed) {
				failed <- err
			}
		}(srv)
	}

	var result error
	select {
	case <-ctx.Done():
	case result = <-failed:
	}
	stop()

	sctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	for _, srv := range append(servers, health) {
		if err := srv.Shutdown(sctx); err != nil {
			log.Println("shutdown failed:", err)
		}
	}
	wg.Wait()
	return result
}

func newServer(addr string, h http.Handler, cert tls.Certificate, clients *x509.CertPool) *http.Server {
	return &http.Server{
		Addr:              addr,
		Handler:           h,
		ReadHeaderTimeout: 5 * time.Second,
		ReadTimeout:       30 * time.Second,
		WriteTimeout:      30 * time.Second,
		IdleTimeout:       60 * time.Second,
		TLSConfig: &tls.Config{
			MinVersion:   tls.VersionTLS13,
			Certificates: []tls.Certificate{cert},
			ClientCAs:    clients,
			ClientAuth:   tls.RequireAndVerifyClientCert,
		},
	}
}

func loadPool(path string) (*x509.CertPool, error) {
	pem, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	pool := x509.NewCertPool()
	if !pool.AppendCertsFromPEM(pem) {
		return nil, fmt.Errorf("no certs found in %s", path)
	}
	return pool, nil
}

func envOr(key, def string) string {
	if v := os.Getenv(key); v != "" {
		return v
	}
	return def
}
