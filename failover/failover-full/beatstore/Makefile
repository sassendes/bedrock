VERSION ?= 1.0
IMAGE ?= ghcr.io/sassendes/bedrock-beatstore:$(VERSION)

.PHONY: build vet test image print-image
build:
	go build ./...
vet:
	go vet ./...
test:
	go test -race ./...
image:
	docker build -t $(IMAGE) .
print-image:
	@echo $(IMAGE)
