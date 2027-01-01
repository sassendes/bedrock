#!/bin/bash
set -euo pipefail
KUBECTL_VERSION=v1.36.8
KUBECTL_SHA512_amd64=8c4ed7dcaba2a1722c0b4d239068b67f3c6bee46102d37982bb4eb851d2791a56dc1a46690d9c92993777b467685134bd49b5a34ce51ff0be25764143f68e242
KUBECTL_SHA512_arm64=e0a37ff7a8f3702d0e911585d9fa8eecf007cc1a5f8152fc5cc045fbfb3e3be6d3386ea4c682ca9f081b9d025393816d7c24016b2bb3d760e8f39b8c611f0249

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
