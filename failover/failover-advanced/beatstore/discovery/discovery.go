package discovery

import (
	"context"
	"log"
	"net"
	"slices"
	"sync/atomic"
	"time"
)

type Discover struct {
	name  string
	port  string
	self  string
	every time.Duration
	peers atomic.Pointer[[]string]
}

func NewDiscover(name, port, self string, every time.Duration) *Discover {
	return &Discover{name: name, port: port, self: self, every: every}
}

func (d *Discover) Peers() []string {
	p := d.peers.Load()
	if p == nil {
		return nil
	}
	return slices.Clone(*p)
}

func (d *Discover) Run(ctx context.Context) {
	t := time.NewTicker(d.every)
	defer t.Stop()
	for {
		if err := d.refresh(ctx); err != nil {
			log.Println("discover refresh failed:", err)
		}
		select {
		case <-ctx.Done():
			return
		case <-t.C:
		}
	}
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
		if ip != d.self {
			peers = append(peers, net.JoinHostPort(ip, d.port))
		}
	}
	slices.Sort(peers)
	d.peers.Store(&peers)
	return nil
}
