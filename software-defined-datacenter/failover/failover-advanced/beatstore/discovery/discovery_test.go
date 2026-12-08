package discovery

import (
	"context"
	"slices"
	"testing"
	"time"
)

func TestRefreshResolvesAndKeepsOthers(t *testing.T) {
	d := NewDiscover("localhost", "7000", "10.9.9.9", time.Second)
	if err := d.refresh(context.Background()); err != nil {
		t.Fatal(err)
	}
	if !slices.Contains(d.Peers(), "127.0.0.1:7000") {
		t.Fatalf("got %v", d.Peers())
	}
}

func TestRefreshDropsSelf(t *testing.T) {
	d := NewDiscover("localhost", "7000", "127.0.0.1", time.Second)
	if err := d.refresh(context.Background()); err != nil {
		t.Fatal(err)
	}
	if slices.Contains(d.Peers(), "127.0.0.1:7000") {
		t.Fatal("own ip is still in the list")
	}
}

func TestRefreshKeepsLastListOnError(t *testing.T) {
	d := NewDiscover("localhost", "7000", "10.9.9.9", time.Second)
	if err := d.refresh(context.Background()); err != nil {
		t.Fatal(err)
	}
	before := d.Peers()
	d.name = "beatstore.invalid"
	if err := d.refresh(context.Background()); err == nil {
		t.Fatal("expected a lookup error")
	}
	if !slices.Equal(d.Peers(), before) {
		t.Fatalf("list changed from %v to %v", before, d.Peers())
	}
}

func TestPeersBeforeFirstRefresh(t *testing.T) {
	d := NewDiscover("localhost", "7000", "10.9.9.9", time.Second)
	if d.Peers() != nil {
		t.Fatal("expected nil before the first refresh")
	}
}

func TestPeersReturnsACopy(t *testing.T) {
	d := NewDiscover("localhost", "7000", "10.9.9.9", time.Second)
	if err := d.refresh(context.Background()); err != nil {
		t.Fatal(err)
	}
	got := d.Peers()
	want := slices.Clone(got)
	got[0] = "changed"
	if !slices.Equal(d.Peers(), want) {
		t.Fatal("caller edit reached the shared list")
	}
}
