package beat

import (
	"crypto/ed25519"
	"encoding/binary"
	"encoding/json"
)

const beatDomain = "bedrock-beatstore-beat"

type Beat struct {
	Writer string          `json:"writer"`
	Seq    int64           `json:"seq"`
	Data   json.RawMessage `json:"data,omitempty"`
	Sig    []byte          `json:"sig,omitempty"`
}

func (b *Beat) signingBytes() []byte {
	out := make([]byte, 0, len(beatDomain)+4+len(b.Writer)+8+len(b.Data))
	out = append(out, beatDomain...)
	out = binary.BigEndian.AppendUint32(out, uint32(len(b.Writer)))
	out = append(out, b.Writer...)
	out = binary.BigEndian.AppendUint64(out, uint64(b.Seq))
	out = append(out, b.Data...)
	return out
}

func (b *Beat) Sign(priv ed25519.PrivateKey) error {
	if len(b.Data) > 0 {
		c, err := json.Marshal(b.Data)
		if err != nil {
			return err
		}
		b.Data = c
	}
	b.Sig = ed25519.Sign(priv, b.signingBytes())
	return nil
}

func (b *Beat) Verify(pub ed25519.PublicKey) bool {
	if len(pub) != ed25519.PublicKeySize || len(b.Sig) != ed25519.SignatureSize {
		return false
	}
	return ed25519.Verify(pub, b.signingBytes(), b.Sig)
}
