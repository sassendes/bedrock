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
      id = "fr-par-1/33333333-3333-3333-3333-333333333333"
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

run "buys_forty_machines_with_every_bus_off" {
  command = plan

  assert {
    condition     = length(scaleway_instance_server.machine) == 40
    error_message = "The layout should buy 40 machines with every bus off."
  }

  assert {
    condition     = length([for name, machine in scaleway_instance_server.machine : name if startswith(name, "event-buses")]) == 0
    error_message = "No event bus machine should exist while every bus is off."
  }
}

run "buys_the_bus_pool_only_when_a_bus_is_on" {
  command = plan

  variables {
    event_buses = ["kafka"]
  }

  assert {
    condition     = length(scaleway_instance_server.machine) == 43
    error_message = "One bus on should add one bus machine per main zone."
  }

  assert {
    condition     = toset([for name, machine in scaleway_instance_server.machine : machine.zone if startswith(name, "event-buses")]) == toset(["fr-par-1", "fr-par-2", "fr-par-3"])
    error_message = "The bus machines should sit one in each Paris zone."
  }
}

run "places_every_site_in_its_own_region" {
  command = plan

  assert {
    condition     = alltrue([for name, machine in scaleway_instance_server.machine : startswith(machine.zone, "fr-par") if !startswith(name, "dr-") && !startswith(name, "streams-")])
    error_message = "Every main machine should sit in Paris."
  }

  assert {
    condition     = alltrue([for name, machine in scaleway_instance_server.machine : startswith(machine.zone, "nl-ams") if startswith(name, "dr-") && !startswith(name, "dr-pvc-streams")])
    error_message = "Every DR machine should sit in Amsterdam."
  }

  assert {
    condition     = alltrue([for name, machine in scaleway_instance_server.machine : startswith(machine.zone, "pl-waw") if startswith(name, "dr-pvc-streams") || startswith(name, "streams-edge")])
    error_message = "The streams and their edges should sit in Warsaw."
  }

  assert {
    condition     = length(scaleway_vpc_private_network.region) == 3
    error_message = "Each of the three regions should get one private network."
  }
}

run "keeps_each_database_cluster_in_one_zone" {
  command = plan

  assert {
    condition     = toset([for name, machine in scaleway_instance_server.machine : machine.zone if startswith(name, "db-cluster-1")]) == toset(["fr-par-1"])
    error_message = "cluster-1 should live in par1 only."
  }

  assert {
    condition     = toset([for name, machine in scaleway_instance_server.machine : machine.zone if startswith(name, "db-cluster-2")]) == toset(["fr-par-2"])
    error_message = "cluster-2 should live in par2 only."
  }

  assert {
    condition     = toset([for name, machine in scaleway_instance_server.machine : machine.zone if startswith(name, "db-cluster-3")]) == toset(["fr-par-3"])
    error_message = "cluster-3 should live in par3 only."
  }
}

run "spreads_the_edges_of_every_site_across_zones" {
  command = plan

  assert {
    condition     = length(toset([for name, machine in scaleway_instance_server.machine : machine.zone if startswith(name, "edge-")])) == 3
    error_message = "The three Paris edges should sit in three zones."
  }

  assert {
    condition     = length(toset([for name, machine in scaleway_instance_server.machine : machine.zone if startswith(name, "dr-edge")])) == 2
    error_message = "The two DR edges should sit in two zones."
  }

  assert {
    condition     = length(toset([for name, machine in scaleway_instance_server.machine : machine.zone if startswith(name, "streams-edge")])) == 2
    error_message = "The two Warsaw edges should sit in two zones."
  }
}

run "groups_only_machines_that_share_a_zone" {
  command = plan

  assert {
    condition     = length(scaleway_instance_placement_group.pool) == 11
    error_message = "Placement groups should exist only where a pool has two machines or more in one zone."
  }

  assert {
    condition     = !contains(keys(scaleway_instance_placement_group.pool), "edge|fr-par-1")
    error_message = "A pool with one machine in a zone needs no placement group."
  }
}

run "gives_every_machine_a_public_address_at_bootstrap" {
  command = plan

  assert {
    condition     = length(scaleway_instance_ip.public) == 40
    error_message = "Every machine should get a public address while public_ips is on."
  }
}

run "keeps_public_addresses_on_the_edges_only_after_lockdown" {
  command = plan

  variables {
    public_ips = false
  }

  assert {
    condition     = length(scaleway_instance_ip.public) == 7
    error_message = "Only the seven edges should keep a public address."
  }

  assert {
    condition     = alltrue([for name, ip in scaleway_instance_ip.public : startswith(name, "edge-") || startswith(name, "dr-edge") || startswith(name, "streams-edge")])
    error_message = "A machine that is not an edge kept its public address."
  }

  assert {
    condition     = scaleway_instance_server.machine["db-cluster-1-par1-1"].ip_id == null
    error_message = "A database machine should have no public address after lockdown."
  }
}

run "names_every_machine_after_its_pool_zone_and_number" {
  command = plan

  assert {
    condition     = contains(keys(scaleway_instance_server.machine), "control-plane-par1-2") && contains(keys(scaleway_instance_server.machine), "dr-edge-ams2-1") && contains(keys(scaleway_instance_server.machine), "streams-edge-waw2-1")
    error_message = "Machine names should follow pool, short zone and number."
  }
}
