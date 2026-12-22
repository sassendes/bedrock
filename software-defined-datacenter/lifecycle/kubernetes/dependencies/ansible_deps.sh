#!/bin/bash
set -euo pipefail
KUBECTL_VERSION=v1.36.4
KUBECTL_SHA512_amd64=611ab5bb43640f4eb37302faddde2dbb900e0b79d3e96286acd86a6935b55ad766b7083aa1dcf0e7806da43de5055b1f7056454aaff33d6fabf11cf5c7b41f7d
KUBECTL_SHA512_arm64=583f43c85ab8fb884dad26c1650085b073148c390f618dbe89f9d0780a0cf503374c42a8281d377fb13c1b9c9ad677ede6e4e924b09cea2b5482ecf3af300467

apt update
apt install -y ansible python3-pip jq curl
pip3 install kubernetes --break-system-packages
ansible-galaxy collection install kubernetes.core

if ! command -v kubectl >/dev/null; then
  arch=$(dpkg --print-architecture)
  sum="KUBECTL_SHA512_$arch"
  [ -n "${!sum:-}" ] || { echo "no pinned kubectl for $arch, install kubectl $KUBECTL_VERSION by hand"; exit 1; }
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  curl -fsSL "https://dl.k8s.io/$KUBECTL_VERSION/kubernetes-client-linux-$arch.tar.gz" -o "$tmp/client.tar.gz"
  echo "${!sum}  $tmp/client.tar.gz" | sha512sum -c -
  tar -xzf "$tmp/client.tar.gz" -C "$tmp" kubernetes/client/bin/kubectl
  install -m 0755 "$tmp/kubernetes/client/bin/kubectl" /usr/local/bin/kubectl
fi
echo ">> deps done"
