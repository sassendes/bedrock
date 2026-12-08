package store

import (
	"cmp"
	"slices"
	"sync"
	"time"

	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/beat"
)

const keep = 60

type Entry struct {
	Beat beat.Beat
	At   time.Time
}

type Store struct {
	mu    sync.RWMutex
	beats map[string][]Entry
}

func NewStore() *Store {
	return &Store{beats: make(map[string][]Entry)}
}

func (s *Store) Put(b beat.Beat) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	hist := s.beats[b.Writer]
	for _, e := range hist {
		if e.Beat.Seq == b.Seq {
			return false
		}
	}
	if len(hist) == keep && b.Seq < hist[0].Beat.Seq {
		return false
	}
	hist = append(hist, Entry{Beat: b, At: time.Now()})
	slices.SortFunc(hist, func(x, y Entry) int {
		return cmp.Compare(x.Beat.Seq, y.Beat.Seq)
	})
	if len(hist) > keep {
		hist = slices.Clone(hist[len(hist)-keep:])
	}
	s.beats[b.Writer] = hist
	return true
}

func (s *Store) History(writer string) []Entry {
	s.mu.RLock()
	defer s.mu.RUnlock()
	return slices.Clone(s.beats[writer])
}

func (s *Store) All() []beat.Beat {
	s.mu.RLock()
	defer s.mu.RUnlock()
	var out []beat.Beat
	for _, hist := range s.beats {
		for _, e := range hist {
			out = append(out, e.Beat)
		}
	}
	return out
}
