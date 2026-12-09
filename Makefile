INVENTORY ?= software-defined-datacenter/declarations/lifecycle/config/hosts.ini

.PHONY: teardown deploy redeploy check check-allowlist rotate-proof-key rotate-openbao-cert rotate-openbao-seal rotate-grafana-password add-replica
teardown:
	ansible-playbook -i $(INVENTORY) software-defined-datacenter/declarations/lifecycle/bootstrap/bedrock-teardown.yml

deploy:
	ansible-playbook -i $(INVENTORY) software-defined-datacenter/declarations/lifecycle/bootstrap/bedrock-bootstrap.yml
redeploy: teardown deploy
check: check-allowlist
	ansible-playbook -i software-defined-datacenter/declarations/lifecycle/config/hosts.example.ini software-defined-datacenter/declarations/lifecycle/bootstrap/bedrock-bootstrap.yml --syntax-check
check-allowlist:
	@f=software-defined-datacenter/declarations/kyverno/admission/registry-allowlist.yaml; n=$$(grep -c "p.matches(r'" $$f); u=$$(grep -o "p.matches(r'[^']*')" $$f | sort -u | wc -l); \
	if [ "$$n" -lt 3 ] || [ "$$u" -ne 1 ]; then echo "the registry allowlists in $$f drifted: $$n patterns, $$u different"; exit 1; fi
rotate-proof-key:
	ansible-playbook software-defined-datacenter/declarations/lifecycle/rotations/failover/rotate-proof-key.yml
rotate-openbao-cert:
	ansible-playbook software-defined-datacenter/declarations/lifecycle/rotations/openbao/rotate-openbao-cert.yml
rotate-openbao-seal:
	ansible-playbook software-defined-datacenter/declarations/lifecycle/rotations/openbao/rotate-openbao-seal.yml
rotate-grafana-password:
	ansible-playbook software-defined-datacenter/declarations/lifecycle/rotations/grafana/rotate-grafana-password.yml
add-replica:
	ansible-playbook software-defined-datacenter/declarations/lifecycle/database/add-live-replica.yml -e replica=$(REPLICA)
