VERSION ?= 0.6
IMAGE ?= ghcr.io/sassendes/bedrock-failover:$(VERSION)

.PHONY: build vet test image print-image
build:
	go build ./...
vet:
	go vet ./...
test:
	go test ./...
image:
	docker build -t $(IMAGE) .
print-image:
	@echo $(IMAGE)
