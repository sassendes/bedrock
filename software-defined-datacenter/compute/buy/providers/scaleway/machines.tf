locals {
  floors_file = yamldecode(file("${path.module}/../../floors.yaml")).pools

  floors = {
    for name, floor in local.floors_file : name => {
      vcpu = try(
        floor.vcpu,
        local.floors_file[floor.same_as].vcpu,
        sum(concat([0], [for bus in var.event_buses : floor.per_bus[bus].vcpu])),
      )
      ram_gb = try(
        floor.ram_gb,
        local.floors_file[floor.same_as].ram_gb,
        sum(concat([0], [for bus in var.event_buses : floor.per_bus[bus].ram_gb])),
      )
      disk_gb = try(
        floor.disk_gb,
        local.floors_file[floor.same_as].disk_gb,
        sum(concat([0], [for bus in var.event_buses : floor.per_bus[bus].disk_gb])),
      )
      iops  = try(floor.iops, local.floors_file[floor.same_as].iops, 5000)
      grows = try(floor.grows_with, local.floors_file[floor.same_as].grows_with, "") == "data"
    }
  }

  disks = {
    for name, floor in local.floors : name => max(floor.disk_gb, floor.grows ? var.expected_data_gb * 3 : 0)
  }

  missing_types = setsubtract(keys(local.pools), keys(var.instance_types))

  chosen_types = toset([
    for machine in values(local.machines) : "${var.instance_types[machine.pool]}|${machine.zone}"
    if contains(keys(var.instance_types), machine.pool)
  ])

  bought = toset(flatten([
    for zone, listed in data.scaleway_instance_servers.bought : [
      for server in listed.servers : "${server.name}|${server.type}|${zone}"
    ]
  ]))

  groups = {
    for machine in values(local.machines) : "${machine.pool}|${machine.zone}" => machine.name...
  }

  placement_groups = {
    for group, names in local.groups : group => names if length(names) > 1
  }
}

resource "terraform_data" "inputs" {
  lifecycle {
    precondition {
      condition     = length(local.missing_types) == 0
      error_message = "instance_types has no type for: ${join(", ", sort(local.missing_types))}."
    }
  }
}

data "scaleway_instance_server_type" "chosen" {
  for_each = local.chosen_types

  name = split("|", each.key)[0]
  zone = split("|", each.key)[1]
}

data "scaleway_instance_servers" "bought" {
  for_each = toset([for machine in values(local.machines) : machine.zone])

  zone       = each.key
  project_id = var.project_id
}

resource "scaleway_iam_ssh_key" "engine" {
  name       = "bedrock-engine"
  public_key = var.ssh_public_key
  project_id = var.project_id
}

resource "scaleway_instance_placement_group" "pool" {
  for_each = local.placement_groups

  name        = "bedrock-${replace(each.key, "|", "-")}"
  zone        = split("|", each.key)[1]
  policy_type = "max_availability"
  tags        = ["bedrock"]
}

resource "scaleway_instance_ip" "public" {
  for_each = { for name, machine in local.machines : name => machine if var.public_ips || machine.public }

  zone = each.value.zone
  type = "routed_ipv4"
  tags = ["bedrock", "machine:${each.key}"]
}

resource "scaleway_instance_server" "machine" {
  for_each = local.machines

  name               = each.key
  type               = lookup(var.instance_types, each.value.pool, "")
  image              = "ubuntu_noble"
  zone               = each.value.zone
  enable_dynamic_ip  = false
  ip_id              = try(scaleway_instance_ip.public[each.key].id, null)
  placement_group_id = try(scaleway_instance_placement_group.pool["${each.value.pool}|${each.value.zone}"].id, null)

  tags = [
    "bedrock",
    "pool:${each.value.pool}",
    "slot:${each.value.slot}",
    "zone:${each.value.zone}",
  ]

  root_volume {
    volume_type           = "sbs_volume"
    size_in_gb            = local.disks[each.value.pool]
    sbs_iops              = local.floors[each.value.pool].iops
    delete_on_termination = true
  }

  private_network {
    pn_id = scaleway_vpc_private_network.region[each.value.region].id
  }

  depends_on = [scaleway_iam_ssh_key.engine, terraform_data.inputs]

  lifecycle {
    precondition {
      condition = try(
        data.scaleway_instance_server_type.chosen["${var.instance_types[each.value.pool]}|${each.value.zone}"].cpu >= local.floors[each.value.pool].vcpu &&
        data.scaleway_instance_server_type.chosen["${var.instance_types[each.value.pool]}|${each.value.zone}"].ram >= local.floors[each.value.pool].ram_gb * 1000000000,
        true
      )
      error_message = "${each.key} uses a type under the ${each.value.pool} floor of ${local.floors[each.value.pool].vcpu} vCPU and ${local.floors[each.value.pool].ram_gb} GB."
    }

    precondition {
      condition = try(
        data.scaleway_instance_server_type.chosen["${var.instance_types[each.value.pool]}|${each.value.zone}"].availability != "shortage" ||
        contains(local.bought, "${each.key}|${var.instance_types[each.value.pool]}|${each.value.zone}"),
        true
      )
      error_message = "${lookup(var.instance_types, each.value.pool, "")} is out of stock in ${each.value.zone} for ${each.key}, which is not bought yet."
    }
  }
}
