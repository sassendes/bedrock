INVENTORY ?= software-defined-datacenter/lifecycle/kubernetes/config/hosts.ini
EDGE_INVENTORY ?= software-defined-datacenter/lifecycle/edge/config/hosts.ini

.PHONY: teardown deploy redeploy upgrade edge check check-allowlist rotate-proof-key rotate-openbao-cert rotate-openbao-seal rotate-grafana-password remove-longhorn-key add-replica
teardown:
	ansible-playbook -i $(INVENTORY) software-defined-datacenter/lifecycle/kubernetes/bootstrap/bedrock-teardown.yml

deploy:
	ansible-playbook -i $(INVENTORY) software-defined-datacenter/lifecycle/kubernetes/bootstrap/bedrock-bootstrap.yml
redeploy: teardown deploy
upgrade:
	ansible-playbook -i $(INVENTORY) software-defined-datacenter/lifecycle/kubernetes/upgrades/rke2.yml
edge:
	ansible-playbook -i $(EDGE_INVENTORY) software-defined-datacenter/lifecycle/edge/edge.yml
check: check-allowlist
	ansible-playbook -i software-defined-datacenter/lifecycle/kubernetes/config/hosts.example.ini software-defined-datacenter/lifecycle/kubernetes/bootstrap/bedrock-bootstrap.yml --syntax-check
	ansible-playbook -i software-defined-datacenter/lifecycle/kubernetes/config/hosts.example.ini software-defined-datacenter/lifecycle/kubernetes/upgrades/rke2.yml --syntax-check
	ansible-playbook -i software-defined-datacenter/lifecycle/edge/config/hosts.example.ini software-defined-datacenter/lifecycle/edge/edge.yml --syntax-check
check-allowlist:
	@f=software-defined-datacenter/declarations/kyverno/admission/registry-allowlist.yaml; n=$$(grep -c "p.matches(r'" $$f); u=$$(grep -o "p.matches(r'[^']*')" $$f | sort -u | wc -l); \
	if [ "$$n" -lt 3 ] || [ "$$u" -ne 1 ]; then echo "the registry allowlists in $$f drifted: $$n patterns, $$u different"; exit 1; fi
rotate-proof-key:
	ansible-playbook software-defined-datacenter/lifecycle/kubernetes/rotations/failover/rotate-proof-key.yml
rotate-openbao-cert:
	ansible-playbook software-defined-datacenter/lifecycle/kubernetes/rotations/openbao/rotate-openbao-cert.yml
rotate-openbao-seal:
	ansible-playbook software-defined-datacenter/lifecycle/kubernetes/rotations/openbao/rotate-openbao-seal.yml
rotate-grafana-password:
	ansible-playbook software-defined-datacenter/lifecycle/kubernetes/rotations/grafana/rotate-grafana-password.yml
remove-longhorn-key:
	ansible-playbook software-defined-datacenter/lifecycle/kubernetes/rotations/longhorn/remove-longhorn-key.yml
add-replica:
	ansible-playbook software-defined-datacenter/lifecycle/kubernetes/database/add-live-replica.yml -e replica=$(REPLICA)
