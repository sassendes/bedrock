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

run "refuses_a_pool_with_no_instance_type" {
  command = plan

  variables {
    instance_types = {
      control-plane = "POP2-HC-4C-8G"
    }
  }

  expect_failures = [terraform_data.inputs]
}

run "refuses_a_bus_on_with_no_bus_type" {
  command = plan

  variables {
    event_buses = ["kafka"]
    instance_types = {
      control-plane    = "POP2-HC-4C-8G"
      platform         = "POP2-HC-4C-8G"
      observability    = "POP2-4C-16G"
      app              = "POP2-HC-8C-16G"
      edge             = "POP2-HC-8C-16G"
      db-cluster-1     = "POP2-8C-32G"
      db-cluster-2     = "POP2-8C-32G"
      db-cluster-3     = "POP2-8C-32G"
      dr-control-plane = "POP2-HC-4C-8G"
      dr-cluster-1     = "POP2-8C-32G"
      dr-cluster-2     = "POP2-8C-32G"
      dr-edge          = "POP2-HC-8C-16G"
      dr-pvc-streams   = "POP2-HC-2C-4G"
      streams-edge     = "POP2-HC-2C-4G"
    }
  }

  expect_failures = [terraform_data.inputs]
}

run "refuses_a_type_with_too_few_cpus" {
  command = plan

  override_data {
    target = data.scaleway_instance_server_type.chosen
    values = {
      cpu          = 2
      ram          = 274877906944
      availability = "available"
    }
  }

  expect_failures = [scaleway_instance_server.machine]
}

run "refuses_a_type_with_too_little_ram" {
  command = plan

  override_data {
    target = data.scaleway_instance_server_type.chosen
    values = {
      cpu          = 64
      ram          = 4294967296
      availability = "available"
    }
  }

  expect_failures = [scaleway_instance_server.machine]
}

run "refuses_a_type_in_shortage" {
  command = plan

  override_data {
    target = data.scaleway_instance_server_type.chosen
    values = {
      cpu          = 64
      ram          = 274877906944
      availability = "shortage"
    }
  }

  expect_failures = [scaleway_instance_server.machine]
}

run "a_shortage_leaves_machines_already_bought_alone" {
  command = plan

  override_data {
    target = data.scaleway_instance_server_type.chosen
    values = {
      cpu          = 64
      ram          = 274877906944
      availability = "shortage"
    }
  }

  override_data {
    target = data.scaleway_instance_servers.bought
    values = {
      servers = [for name, type in {
        "control-plane-par1-1"    = "POP2-HC-4C-8G"
        "control-plane-par1-2"    = "POP2-HC-4C-8G"
        "control-plane-par2-1"    = "POP2-HC-4C-8G"
        "control-plane-par2-2"    = "POP2-HC-4C-8G"
        "control-plane-par3-1"    = "POP2-HC-4C-8G"
        "platform-par1-1"         = "POP2-HC-4C-8G"
        "platform-par1-2"         = "POP2-HC-4C-8G"
        "platform-par2-1"         = "POP2-HC-4C-8G"
        "platform-par2-2"         = "POP2-HC-4C-8G"
        "platform-par3-1"         = "POP2-HC-4C-8G"
        "observability-par1-1"    = "POP2-4C-16G"
        "observability-par1-2"    = "POP2-4C-16G"
        "observability-par2-1"    = "POP2-4C-16G"
        "observability-par2-2"    = "POP2-4C-16G"
        "observability-par3-1"    = "POP2-4C-16G"
        "app-par1-1"              = "POP2-HC-8C-16G"
        "app-par2-1"              = "POP2-HC-8C-16G"
        "app-par3-1"              = "POP2-HC-8C-16G"
        "edge-par1-1"             = "POP2-HC-8C-16G"
        "edge-par2-1"             = "POP2-HC-8C-16G"
        "edge-par3-1"             = "POP2-HC-8C-16G"
        "db-cluster-1-par1-1"     = "POP2-8C-32G"
        "db-cluster-1-par1-2"     = "POP2-8C-32G"
        "db-cluster-1-par1-3"     = "POP2-8C-32G"
        "db-cluster-2-par2-1"     = "POP2-8C-32G"
        "db-cluster-2-par2-2"     = "POP2-8C-32G"
        "db-cluster-2-par2-3"     = "POP2-8C-32G"
        "db-cluster-3-par3-1"     = "POP2-8C-32G"
        "db-cluster-3-par3-2"     = "POP2-8C-32G"
        "dr-control-plane-ams1-1" = "POP2-HC-4C-8G"
        "dr-cluster-1-ams1-1"     = "POP2-8C-32G"
        "dr-cluster-1-ams1-2"     = "POP2-8C-32G"
        "dr-cluster-2-ams2-1"     = "POP2-8C-32G"
        "dr-cluster-2-ams2-2"     = "POP2-8C-32G"
        "dr-edge-ams1-1"          = "POP2-HC-8C-16G"
        "dr-edge-ams2-1"          = "POP2-HC-8C-16G"
        "dr-pvc-streams-waw1-1"   = "POP2-HC-2C-4G"
        "dr-pvc-streams-waw2-1"   = "POP2-HC-2C-4G"
        "streams-edge-waw1-1"     = "POP2-HC-2C-4G"
        "streams-edge-waw2-1"     = "POP2-HC-2C-4G"
        } : {
        name                             = name
        type                             = type
        boot_type                        = "local"
        bootscript_id                    = ""
        enable_dynamic_ip                = false
        id                               = ""
        image                            = ""
        organization_id                  = ""
        placement_group_id               = ""
        placement_group_policy_respected = true
        private_ips                      = []
        project_id                       = ""
        public_ips                       = []
        security_group_id                = ""
        state                            = "running"
        tags                             = []
        zone                             = ""
      }]
    }
  }

  assert {
    condition     = length(scaleway_instance_server.machine) == 40
    error_message = "A type out of stock should only stop machines that are not bought yet."
  }
}

run "accepts_a_type_that_is_only_scarce" {
  command = plan

  override_data {
    target = data.scaleway_instance_server_type.chosen
    values = {
      cpu          = 64
      ram          = 274877906944
      availability = "scarce"
    }
  }

  assert {
    condition     = length(scaleway_instance_server.machine) == 40
    error_message = "A scarce type is still sold and should not stop the plan."
  }
}

run "refuses_an_unknown_event_bus" {
  command = plan

  variables {
    event_buses = ["rabbitmq"]
  }

  expect_failures = [var.event_buses]
}

run "refuses_negative_expected_data" {
  command = plan

  variables {
    expected_data_gb = -1
  }

  expect_failures = [var.expected_data_gb]
}

run "refuses_a_key_that_is_not_ssh" {
  command = plan

  variables {
    ssh_public_key = "not a key"
  }

  expect_failures = [var.ssh_public_key]
}

run "refuses_a_short_state_passphrase" {
  command = plan

  variables {
    state_passphrase = "short"
  }

  expect_failures = [var.state_passphrase]
}
