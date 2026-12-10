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
