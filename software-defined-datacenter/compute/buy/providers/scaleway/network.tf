locals {
  subnets = {
    fr-par = "10.10.0.0/20"
    nl-ams = "10.20.0.0/20"
    pl-waw = "10.30.0.0/20"
  }

  regions = toset([for machine in values(local.machines) : machine.region])
}

resource "scaleway_vpc" "region" {
  for_each = local.regions

  name   = "bedrock-${each.key}"
  region = each.key
  tags   = ["bedrock"]
}

resource "scaleway_vpc_private_network" "region" {
  for_each = local.regions

  name   = "bedrock-${each.key}"
  region = each.key
  vpc_id = scaleway_vpc.region[each.key].id
  tags   = ["bedrock"]

  ipv4_subnet {
    subnet = local.subnets[each.key]
  }
}
