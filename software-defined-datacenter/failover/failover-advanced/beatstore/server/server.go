package server

import (
	"encoding/json"
	"io"
	"log"
	"net/http"

	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/beat"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/ring"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-advanced/beatstore/store"
)

const (
	writerCap = 64 << 10
	boardCap  = 8 << 20
)

// part 1: receiving beats

func FromWriters(s *store.Store, r *ring.Ring, forward func(beat.Beat)) http.HandlerFunc {
	return receive(s, r, forward, writerCap)
}

func FromBoards(s *store.Store, r *ring.Ring, forward func(beat.Beat)) http.HandlerFunc {
	return receive(s, r, forward, boardCap)
}

func receive(s *store.Store, r *ring.Ring, forward func(beat.Beat), limit int64) http.HandlerFunc {
	return func(w http.ResponseWriter, req *http.Request) {
		if req.Method != http.MethodPost {
			http.NotFound(w, req)
			return
		}
		req.Body = http.MaxBytesReader(w, req.Body, limit)
		dec := json.NewDecoder(req.Body)
		dec.DisallowUnknownFields()
		var beats []beat.Beat
		if err := dec.Decode(&beats); err != nil {
			http.Error(w, "bad request", http.StatusBadRequest)
			return
		}
		if _, err := dec.Token(); err != io.EOF {
			http.Error(w, "bad request", http.StatusBadRequest)
			return
		}
		rejected := 0
		for _, b := range beats {
			pub, ok := r.Key(b.Writer)
			if !ok || !b.Verify(pub) {
				rejected++
				continue
			}
			if s.Put(b) {
				forward(b)
			}
		}
		if rejected > 0 {
			log.Println("rejected beats:", rejected)
		}
		w.WriteHeader(http.StatusNoContent)
	}
}

// part 2: giving beats

func GiveBeats(s *store.Store) http.HandlerFunc {
	return func(w http.ResponseWriter, req *http.Request) {
		writer := req.URL.Query().Get("writer")
		if req.Method != http.MethodGet || writer == "" {
			http.NotFound(w, req)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		if err := json.NewEncoder(w).Encode(s.History(writer)); err != nil {
			log.Println("history write failed:", err)
		}
	}
}
