package store

import (
	"sync"
	"sync/atomic"
	"testing"

	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/beat"
)

func newBeat(writer string, seq int64) beat.Beat {
	return beat.Beat{Writer: writer, Seq: seq}
}

func TestPutNewBeat(t *testing.T) {
	s := NewStore()
	if !s.Put(newBeat("a", 1)) {
		t.Fatal("first beat should be new")
	}
}

func TestPutDuplicateSeq(t *testing.T) {
	s := NewStore()
	s.Put(newBeat("a", 1))
	if s.Put(newBeat("a", 1)) {
		t.Fatal("same seq should not be new")
	}
	if len(s.History("a")) != 1 {
		t.Fatal("duplicate was stored")
	}
}

func TestOutOfOrderIsKeptAndSorted(t *testing.T) {
	s := NewStore()
	s.Put(newBeat("a", 1))
	s.Put(newBeat("a", 3))
	if !s.Put(newBeat("a", 2)) {
		t.Fatal("late seq 2 should be new")
	}
	h := s.History("a")
	for i, want := range []int64{1, 2, 3} {
		if h[i].Beat.Seq != want {
			t.Fatalf("position %d has seq %d want %d", i, h[i].Beat.Seq, want)
		}
	}
}

func TestWindowDropsOldest(t *testing.T) {
	s := NewStore()
	for i := int64(1); i <= keep+1; i++ {
		s.Put(newBeat("a", i))
	}
	h := s.History("a")
	if len(h) != keep {
		t.Fatalf("got %d beats want %d", len(h), keep)
	}
	if h[0].Beat.Seq != 2 {
		t.Fatalf("oldest is %d want 2", h[0].Beat.Seq)
	}
}

func TestOlderThanFullWindowIsRejected(t *testing.T) {
	s := NewStore()
	for i := int64(10); i < 10+keep; i++ {
		s.Put(newBeat("a", i))
	}
	if s.Put(newBeat("a", 5)) {
		t.Fatal("beat older than the whole window should be dropped")
	}
}

func TestWritersAreSeparate(t *testing.T) {
	s := NewStore()
	s.Put(newBeat("a", 1))
	if !s.Put(newBeat("b", 1)) {
		t.Fatal("same seq from another writer should be new")
	}
}

func TestAllReturnsEveryBeat(t *testing.T) {
	s := NewStore()
	s.Put(newBeat("a", 1))
	s.Put(newBeat("a", 2))
	s.Put(newBeat("b", 1))
	if got := len(s.All()); got != 3 {
		t.Fatalf("got %d beats want 3", got)
	}
}

func TestEntryHasArrivalTime(t *testing.T) {
	s := NewStore()
	s.Put(newBeat("a", 1))
	if s.History("a")[0].At.IsZero() {
		t.Fatal("arrival time was not set")
	}
}

func TestHistoryReturnsACopy(t *testing.T) {
	s := NewStore()
	s.Put(newBeat("a", 1))
	h := s.History("a")
	h[0].Beat.Seq = 99
	if s.History("a")[0].Beat.Seq != 1 {
		t.Fatal("caller edit reached the store")
	}
}

func TestConcurrentSameSeqOnlyOneWins(t *testing.T) {
	s := NewStore()
	var wg sync.WaitGroup
	var wins atomic.Int32
	for i := 0; i < 50; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			if s.Put(newBeat("a", 1)) {
				wins.Add(1)
			}
		}()
	}
	wg.Wait()
	if wins.Load() != 1 {
		t.Fatalf("%d goroutines won want 1", wins.Load())
	}
	if len(s.History("a")) != 1 {
		t.Fatal("beat was stored more than once")
	}
}
