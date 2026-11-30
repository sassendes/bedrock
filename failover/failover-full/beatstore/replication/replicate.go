package main

import (
	"bytes"
	"context"
	"encoding/json"
	"io"
	"log"
	"net/http"
	"sync"
	"time"
)

const (
	pushEvery   = 10 * time.Second
	sendTimeout = 5 * time.Second
)

type Replicator struct {
	disc   *Discover
	store  *Store
	client *http.Client
	scheme string
}

func NewReplicator(d *Discover, s *Store, c *http.Client) *Replicator {
	return &Replicator{disc: d, store: s, client: c, scheme: "https"}
}

// a new beat goes out right away
func (r *Replicator) Forward(b Beat) {
	go r.push(context.Background(), []Beat{b})
}

// every 10s every beat goes out
func (r *Replicator) Run(ctx context.Context) {
	t := time.NewTicker(pushEvery)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
			r.push(ctx, r.store.All())
		}
	}
}

func (r *Replicator) push(ctx context.Context, beats []Beat) {
	peers := r.disc.Peers()
	if len(beats) == 0 || len(peers) == 0 {
		return
	}
	body, err := json.Marshal(beats)
	if err != nil {
		log.Println("replicate marshal failed:", err)
		return
	}
	var wg sync.WaitGroup
	for _, p := range peers {
		wg.Add(1)
		go func(peer string) {
			defer wg.Done()
			pctx, cancel := context.WithTimeout(ctx, sendTimeout)
			defer cancel()
			url := r.scheme + "://" + peer + "/boards"
			req, err := http.NewRequestWithContext(pctx, http.MethodPost, url, bytes.NewReader(body))
			if err != nil {
				log.Println("replicate to", peer, "failed:", err)
				return
			}
			req.Header.Set("Content-Type", "application/json")
			resp, err := r.client.Do(req)
			if err != nil {
				log.Println("replicate to", peer, "failed:", err)
				return
			}
			defer resp.Body.Close()
			if _, err := io.Copy(io.Discard, resp.Body); err != nil {
				log.Println("replicate to", peer, "failed:", err)
				return
			}
			if resp.StatusCode != http.StatusNoContent {
				log.Println("replicate to", peer, "failed: status", resp.StatusCode)
			}
		}(p)
	}
	wg.Wait()
}
