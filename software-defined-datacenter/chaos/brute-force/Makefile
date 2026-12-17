VERSION ?= 0.1
IMAGE ?= ghcr.io/sassendes/bedrock-brute-force:$(VERSION)

.PHONY: build test image print-image
build:
	cargo build --release
test:
	cargo test
image:
	docker build -t $(IMAGE) .
print-image:
	@echo $(IMAGE)
