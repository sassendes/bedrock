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

run "keeps_every_disk_at_its_floor_with_no_data_expected" {
  command = plan

  assert {
    condition     = scaleway_instance_server.machine["db-cluster-1-par1-1"].root_volume[0].size_in_gb == 500
    error_message = "A database disk should sit at its 500 GB floor with no data expected."
  }

  assert {
    condition     = scaleway_instance_server.machine["edge-par1-1"].root_volume[0].size_in_gb == 50
    error_message = "An edge disk should be 50 GB."
  }

  assert {
    condition     = sum([for machine in scaleway_instance_server.machine : machine.root_volume[0].size_in_gb]) == 11250
    error_message = "Disks at the floors should add up to 11250 GB."
  }
}

run "never_shrinks_a_database_disk_under_its_floor" {
  command = plan

  variables {
    expected_data_gb = 100
  }

  assert {
    condition     = scaleway_instance_server.machine["db-cluster-2-par2-1"].root_volume[0].size_in_gb == 500
    error_message = "Three times 100 GB is under the floor so the floor should win."
  }
}

run "grows_every_database_disk_and_its_dr_copy_with_the_data" {
  command = plan

  variables {
    expected_data_gb = 400
  }

  assert {
    condition     = alltrue([for name, machine in scaleway_instance_server.machine : machine.root_volume[0].size_in_gb == 1200 if startswith(name, "db-cluster") || startswith(name, "dr-cluster")])
    error_message = "Every database disk and its DR copy should be three times the expected data."
  }

  assert {
    condition     = scaleway_instance_server.machine["db-cluster-3-par3-1"].root_volume[0].size_in_gb == 1200
    error_message = "The delayed cluster holds a full copy so its disk must grow too."
  }

  assert {
    condition     = scaleway_instance_server.machine["observability-par1-1"].root_volume[0].size_in_gb == 500
    error_message = "Expected data should never grow a pool that does not hold the database."
  }
}

run "runs_only_the_database_disks_at_fifteen_thousand_iops" {
  command = plan

  assert {
    condition     = alltrue([for name, machine in scaleway_instance_server.machine : machine.root_volume[0].sbs_iops == ((startswith(name, "db-cluster") || startswith(name, "dr-cluster")) ? 15000 : 5000)])
    error_message = "Database disks should run at 15000 IOPS and every other disk at 5000."
  }
}

run "sums_the_disks_of_every_bus_that_is_on" {
  command = plan

  variables {
    event_buses = ["kafka", "nats"]
  }

  assert {
    condition     = scaleway_instance_server.machine["event-buses-par1-1"].root_volume[0].size_in_gb == 600
    error_message = "Kafka and NATS together should give the bus machines 600 GB."
  }
}
