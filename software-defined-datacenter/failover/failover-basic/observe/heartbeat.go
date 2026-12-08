package observe

import (
	"context"
	"crypto/rand"
	"encoding/hex"
	"errors"
	"fmt"
	"os"
	"strconv"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgconn"

	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/proof"
)

type Result string

const (
	ResultUp         Result = "up"
	ResultDown       Result = "down"
	ResultNotPrimary Result = "not-primary"
	ResultRefused    Result = "refused"
)

// Proof is the evidence behind a Result. Every field is checked by dumb code, never interpreted.
type Proof struct {
	Observer   string        `json:"observer"`
	Target     string        `json:"target"`
	Result     Result        `json:"result"`
	Nonce      string        `json:"nonce"`
	EchoNonce  string        `json:"echoNonce"`
	InRecovery bool          `json:"inRecovery"`
	LSN        string        `json:"lsn"`
	SystemID   string        `json:"systemId"`
	Timeline   int64         `json:"timeline"`
	Latency    time.Duration `json:"latencyNs"`
	Reason     string        `json:"reason"`
	Stuck      bool          `json:"stuck,omitempty"`
	Signed     *proof.Signed `json:"signed,omitempty"`
	SignError  string        `json:"signError,omitempty"`
}

type CheckConfig struct {
	Host     string
	Port     int
	Database string
	User     string
	Password string
	// PasswordFile, when set, is read again on every connection, so a rotated secret is picked up
	// without a restart. Password stays the fallback if the file cannot be read.
	PasswordFile string
	Timeout      time.Duration
	TLSMode      string
	RootCA       string
}

// Only a primary that can actually write passes; a standby fails as read only.
const heartbeatSQL = `
WITH hb AS (
    INSERT INTO bedrock.bedrock_heartbeat (observer, nonce, at)
    VALUES ($1, $2, now())
    ON CONFLICT (observer) DO UPDATE SET nonce = $2, at = now()
    RETURNING nonce
)
SELECT hb.nonce,
       pg_is_in_recovery(),
       pg_current_wal_lsn()::text,
       (SELECT system_identifier FROM pg_control_system())::text,
       (SELECT timeline_id FROM pg_control_checkpoint())
FROM hb`

const proveSQL = `SELECT key_id, instance, system_id, timeline, lsn, in_recovery, at_ms, mac FROM bedrock.bedrock_prove($1, $2)`

const sqlStateReadOnly = "25006"
const sqlStateQueryCanceled = "57014"
const sqlStateClassAuth = "28"

func strongCheck(ctx context.Context, cfg CheckConfig, observer, target string) Proof {
	nonce, err := newNonce()
	if err != nil {
		return Proof{Observer: observer, Target: target, Result: ResultDown, Reason: "nonce: " + err.Error()}
	}
	return StrongCheckWithNonce(ctx, cfg, observer, target, nonce)
}

// Only a committed write is up, and only then does postgres sign. An instance that answers but cannot
// commit is stuck: it is down for the vote and never signed.
func StrongCheckWithNonce(ctx context.Context, cfg CheckConfig, observer, target, nonce string) Proof {
	p := Proof{Observer: observer, Target: target, Result: ResultDown, Nonce: nonce}

	ctx, cancel := context.WithTimeout(ctx, cfg.Timeout+cfg.Timeout/2)
	defer cancel()

	start := time.Now()
	conn, err := connect(ctx, cfg)
	if err != nil {
		p.Latency = time.Since(start)
		var pgErr *pgconn.PgError
		if errors.As(err, &pgErr) && strings.HasPrefix(pgErr.Code, sqlStateClassAuth) {
			p.Result = ResultRefused
			p.Reason = "refused: postgres answered and rejected the login (" + pgErr.Code + ")"
			return p
		}
		p.Reason = "connect: " + err.Error()
		return p
	}
	defer conn.Close(context.Background())

	err = conn.QueryRow(ctx, heartbeatSQL, observer, nonce).Scan(&p.EchoNonce, &p.InRecovery, &p.LSN, &p.SystemID, &p.Timeline)
	p.Latency = time.Since(start)

	var pgErr *pgconn.PgError
	switch {
	case errors.As(err, &pgErr) && pgErr.Code == sqlStateReadOnly:
		var recovery bool
		if qerr := conn.QueryRow(ctx, "SELECT pg_is_in_recovery()").Scan(&recovery); qerr == nil && !recovery {
			p.Stuck = true
			p.Reason = "read only but not in recovery: the primary refuses writes"
			return p
		}
		p.Result = ResultNotPrimary
		p.InRecovery = true
		p.Reason = "target is read only, not a primary"
		return p
	case errors.As(err, &pgErr) && pgErr.Code == sqlStateQueryCanceled:
		p.Stuck = true
		p.Reason = "statement timeout: the instance answered but could not write in time"
		return p
	case errors.Is(err, context.DeadlineExceeded):
		p.Stuck = true
		p.Reason = "timeout: connected but no answer within the check deadline"
		return p
	case err != nil:
		p.Stuck = true
		p.Reason = "write: " + err.Error()
		return p
	}

	switch {
	case p.EchoNonce != nonce:
		p.Reason = fmt.Sprintf("nonce mismatch: sent %s, got %s", nonce, p.EchoNonce)
	case p.InRecovery:
		p.Result = ResultNotPrimary
		p.Reason = "pg_is_in_recovery() is true"
	default:
		p.Result = ResultUp
		p.Signed, p.SignError = sign(ctx, conn, nonce, observer)
	}
	return p
}

func newNonce() (string, error) {
	b := make([]byte, 16)
	if _, err := rand.Read(b); err != nil {
		return "", err
	}
	return hex.EncodeToString(b), nil
}

func NewNonce() (string, error) { return newNonce() }

func sign(ctx context.Context, conn *pgx.Conn, challenge, observer string) (*proof.Signed, string) {
	s := proof.Signed{Challenge: challenge, Observer: observer}
	err := conn.QueryRow(ctx, proveSQL, challenge, observer).Scan(&s.KeyID, &s.Instance, &s.SystemID, &s.Timeline, &s.LSN, &s.InRecovery, &s.AtMs, &s.MAC)
	if err != nil {
		return nil, err.Error()
	}
	return &s, ""
}

type ReceiverState struct {
	Status string
	AgeMs  int64
	Err    string
}

// Receiver reads the instance's WAL receiver through bedrock.bedrock_receiver. No row means no stream at all.
func Receiver(ctx context.Context, cfg CheckConfig) ReceiverState {
	ctx, cancel := context.WithTimeout(ctx, cfg.Timeout+cfg.Timeout/2)
	defer cancel()
	conn, err := connect(ctx, cfg)
	if err != nil {
		return ReceiverState{Err: err.Error()}
	}
	defer conn.Close(context.Background())
	var r ReceiverState
	err = conn.QueryRow(ctx, "SELECT status, coalesce(age_ms, -1) FROM bedrock.bedrock_receiver()").Scan(&r.Status, &r.AgeMs)
	if errors.Is(err, pgx.ErrNoRows) {
		return ReceiverState{}
	}
	if err != nil {
		return ReceiverState{Err: err.Error()}
	}
	return r
}

// Standby is what a replica says about itself: how far it replayed and the apply delay it runs with.
// Postgres answers both, so a wrong label in the API cannot change them.
type Standby struct {
	ReplayLSN    string
	ApplyDelayMs int64
}

const standbySQL = `SELECT pg_last_wal_replay_lsn()::text,
       (SELECT setting::bigint FROM pg_settings WHERE name = 'recovery_min_apply_delay')`

func ReadStandby(ctx context.Context, cfg CheckConfig) (Standby, error) {
	ctx, cancel := context.WithTimeout(ctx, cfg.Timeout+cfg.Timeout/2)
	defer cancel()
	conn, err := connect(ctx, cfg)
	if err != nil {
		return Standby{}, err
	}
	defer conn.Close(context.Background())
	var lsn *string
	var delay *int64
	if err := conn.QueryRow(ctx, standbySQL).Scan(&lsn, &delay); err != nil {
		return Standby{}, err
	}
	if lsn == nil {
		return Standby{}, errors.New("not in recovery")
	}
	if delay == nil {
		return Standby{}, errors.New("recovery_min_apply_delay is unreadable")
	}
	return Standby{ReplayLSN: *lsn, ApplyDelayMs: *delay}, nil
}

func ParseLSN(s string) (uint64, bool) {
	hi, lo, ok := strings.Cut(s, "/")
	if !ok {
		return 0, false
	}
	h, err1 := strconv.ParseUint(hi, 16, 32)
	l, err2 := strconv.ParseUint(lo, 16, 32)
	if err1 != nil || err2 != nil {
		return 0, false
	}
	return h<<32 | l, true
}

// connConfig puts the host in the dsn itself: pgx decides TLS while parsing, and with no host it parses the
// default unix socket (/tmp exists even in distroless), drops TLS for it, and setting Host afterwards keeps
// that plaintext config for a tcp address.
func connConfig(cfg CheckConfig) (*pgx.ConnConfig, error) {
	dsn := "host=" + cfg.Host + " port=" + strconv.Itoa(cfg.Port)
	if cfg.TLSMode != "" {
		dsn += " sslmode=" + cfg.TLSMode
	}
	if cfg.RootCA != "" {
		dsn += " sslrootcert=" + cfg.RootCA
	}
	connCfg, err := pgx.ParseConfig(dsn)
	if err != nil {
		return nil, fmt.Errorf("config: %w", err)
	}
	return connCfg, nil
}

func connect(ctx context.Context, cfg CheckConfig) (*pgx.Conn, error) {
	connCfg, err := connConfig(cfg)
	if err != nil {
		return nil, err
	}
	connCfg.Database = cfg.Database
	connCfg.User = cfg.User
	connCfg.Password = cfg.Password
	if cfg.PasswordFile != "" {
		if pw, err := os.ReadFile(cfg.PasswordFile); err == nil && strings.TrimSpace(string(pw)) != "" {
			connCfg.Password = strings.TrimSpace(string(pw))
		}
	}
	connCfg.ConnectTimeout = cfg.Timeout
	connCfg.RuntimeParams["statement_timeout"] = strconv.FormatInt(cfg.Timeout.Milliseconds(), 10)
	connCfg.RuntimeParams["application_name"] = "bedrock-observer"
	connCfg.Fallbacks = nil
	return pgx.ConnectConfig(ctx, connCfg)
}
