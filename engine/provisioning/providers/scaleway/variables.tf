variable "state_passphrase" {
  type      = string
  sensitive = true

  validation {
    condition     = length(var.state_passphrase) >= 16
    error_message = "The state passphrase must be at least 16 characters."
  }
}

variable "event_buses" {
  type    = list(string)
  default = []

  validation {
    condition     = alltrue([for bus in var.event_buses : contains(["nats", "valkey", "kafka"], bus)])
    error_message = "event_buses only takes nats, valkey and kafka."
  }
}

variable "project_id" {
  type = string
}

variable "ssh_public_key" {
  type = string

  validation {
    condition     = can(regex("^ssh-(ed25519|rsa) ", var.ssh_public_key))
    error_message = "ssh_public_key must be an ssh-ed25519 or ssh-rsa public key."
  }
}

variable "instance_types" {
  type = map(string)
}

variable "public_ips" {
  type    = bool
  default = true
}
