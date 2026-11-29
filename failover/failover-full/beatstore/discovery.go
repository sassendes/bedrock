package main

import (
	"context"
	"log"
	"net"
	"slices"
	"sync"
	"time"
)

type Discover struct {
	name  string
	port  string
	self  string
	every time.Duration
	mu    sync.RWMutex
	peers []string
}

func NewDiscover(name, port, self string, every time.Duration) *Discover {
	return &Discover{name: name, port: port, self: self, every: every}
}

func (d *Discover) Peers() []string {
	d.mu.RLock()
	defer d.mu.RUnlock()
	return slices.Clone(d.peers)
}

func (d *Discover) refresh(ctx context.Context) error {
	lctx, cancel := context.WithTimeout(ctx, 3*time.Second)
	defer cancel()
	ips, err := net.DefaultResolver.LookupHost(lctx, d.name)
	if err != nil {
		return err
	}
	peers := make([]string, 0, len(ips))
	for _, ip := range ips {
		if ip == d.self {
			continue
		}
		peers = append(peers, net.JoinHostPort(ip, d.port))
	}
	slices.Sort(peers)
	d.mu.Lock()
	d.peers = peers
	d.mu.Unlock()
	return nil
}

func (d *Discover) Start(ctx context.Context) error {
	err := d.refresh(ctx)
	go d.run(ctx)
	return err
}

func (d *Discover) run(ctx context.Context) {
	t := time.NewTicker(d.every)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
			if err := d.refresh(ctx); err != nil {
				log.Println("discover refresh failed:", err)
			}
		}
	}
}
