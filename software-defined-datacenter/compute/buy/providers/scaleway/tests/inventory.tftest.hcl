mock_provider "scaleway" {
  mock_resource "scaleway_vpc" {
    defaults = {
      id = "fr-par/11111111-1111-1111-1111-111111111111"
    }
  }

  mock_resource "scaleway_vpc_private_network" {
    defaults = {
      id = "fr-par/22222222-2222-2222-2222-222222222222"
    }
  }

  mock_resource "scaleway_instance_ip" {
    defaults = {
      id      = "fr-par-1/33333333-3333-3333-3333-333333333333"
      address = "203.0.113.10"
    }
  }

  mock_resource "scaleway_instance_placement_group" {
    defaults = {
      id = "fr-par-1/44444444-4444-4444-4444-444444444444"
    }
  }

  mock_resource "scaleway_iam_ssh_key" {
    defaults = {
      id = "55555555-5555-5555-5555-555555555555"
    }
  }

  mock_data "scaleway_instance_server_type" {
    defaults = {
      cpu          = 64
      ram          = 274877906944
      availability = "available"
    }
  }
}

variables {
  state_passphrase = "a-passphrase-long-enough"
  project_id       = "00000000-0000-0000-0000-000000000000"
  ssh_public_key   = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAItest engine"
  instance_types = {
    control-plane    = "POP2-HC-4C-8G"
    platform         = "POP2-HC-4C-8G"
    observability    = "POP2-4C-16G"
    app              = "POP2-HC-8C-16G"
    edge             = "POP2-HC-8C-16G"
    db-cluster-1     = "POP2-8C-32G"
    db-cluster-2     = "POP2-8C-32G"
    db-cluster-3     = "POP2-8C-32G"
    event-buses      = "POP2-HC-16C-32G"
    dr-control-plane = "POP2-HC-4C-8G"
    dr-cluster-1     = "POP2-8C-32G"
    dr-cluster-2     = "POP2-8C-32G"
    dr-edge          = "POP2-HC-8C-16G"
    dr-pvc-streams   = "POP2-HC-2C-4G"
    streams-edge     = "POP2-HC-2C-4G"
  }
}

run "prints_the_byoh_inventory_shape" {
  command = apply

  assert {
    condition     = output.inventory.ssh.user == "root"
    error_message = "Scaleway's Ubuntu image lets the engine in as root."
  }

  assert {
    condition     = toset(keys(output.inventory.regions)) == toset(["main", "dr", "streams"])
    error_message = "The inventory should hold the main and DR and streams regions."
  }

  assert {
    condition     = toset(keys(output.inventory.regions.main)) == toset(["main-1", "main-2", "main-3"]) && toset(keys(output.inventory.regions.dr)) == toset(["dr-1", "dr-2"]) && toset(keys(output.inventory.regions.streams)) == toset(["streams-1", "streams-2"])
    error_message = "Each region should hold the datacenter slots from layout.yaml."
  }
}

run "puts_the_right_count_in_every_datacenter" {
  command = apply

  assert {
    condition = [
      length(output.inventory.regions.main["main-1"]),
      length(output.inventory.regions.main["main-2"]),
      length(output.inventory.regions.main["main-3"]),
      length(output.inventory.regions.dr["dr-1"]),
      length(output.inventory.regions.dr["dr-2"]),
      length(output.inventory.regions.streams["streams-1"]),
      length(output.inventory.regions.streams["streams-2"]),
    ] == [11, 11, 7, 4, 3, 2, 2]
    error_message = "With every bus off the datacenters should hold 11 11 7 then 4 3 then 2 2."
  }
}

run "adds_one_machine_per_main_datacenter_when_a_bus_is_on" {
  command = apply

  variables {
    event_buses = ["nats"]
  }

  assert {
    condition = [
      length(output.inventory.regions.main["main-1"]),
      length(output.inventory.regions.main["main-2"]),
      length(output.inventory.regions.main["main-3"]),
    ] == [12, 12, 8]
    error_message = "A bus on should add one machine to each main datacenter."
  }
}

run "fills_in_the_pool_of_every_machine" {
  command = apply

  assert {
    condition     = alltrue(flatten([for region in values(output.inventory.regions) : [for machines in values(region) : [for machine in machines : machine.pool != null && machine.pool != ""]]]))
    error_message = "Scaleway knows every pool so every machine should carry one."
  }

  assert {
    condition     = toset([for machine in output.inventory.regions.main["main-3"] : machine.pool]) == toset(["control-plane", "platform", "observability", "app", "edge", "db-cluster-3"])
    error_message = "main-3 should hold exactly the pools layout.yaml puts there."
  }
}

run "gives_every_machine_a_private_address_field" {
  command = apply

  assert {
    condition     = alltrue(flatten([for region in values(output.inventory.regions) : [for machines in values(region) : [for machine in machines : contains(keys(machine), "private_ip")]]]))
    error_message = "Every machine should carry a private_ip field for the engine."
  }
}

run "keeps_a_public_address_on_every_machine_at_bootstrap" {
  command = apply

  assert {
    condition     = alltrue(flatten([for region in values(output.inventory.regions) : [for machines in values(region) : [for machine in machines : machine.public_ip != null]]]))
    error_message = "Every machine should have a public address while public_ips is on."
  }
}

run "keeps_a_public_address_only_on_the_edges_after_lockdown" {
  command = apply

  variables {
    public_ips = false
  }

  assert {
    condition     = alltrue(flatten([for region in values(output.inventory.regions) : [for machines in values(region) : [for machine in machines : (machine.public_ip != null) == contains(["edge", "dr-edge", "streams-edge"], machine.pool)]]]))
    error_message = "After lockdown only the edges should show a public address."
  }
}
