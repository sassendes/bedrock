locals {
  inventory_machines = {
    for name, server in scaleway_instance_server.machine : name => {
      name       = name
      pool       = local.machines[name].pool
      slot       = local.machines[name].slot
      public_ip  = try(scaleway_instance_ip.public[name].address, null)
      private_ip = try([for ip in server.private_ips : ip.address if !strcontains(ip.address, ":")][0], null)
    }
  }

  slots = distinct([for machine in values(local.machines) : machine.slot])
}

output "inventory" {
  value = {
    ssh = {
      user = "root"
    }
    regions = {
      for region in distinct([for slot in local.slots : regex("^[a-z]+", slot)]) : region => {
        for slot in local.slots : slot => [
          for name in sort(keys(local.inventory_machines)) : {
            name       = name
            pool       = local.inventory_machines[name].pool
            public_ip  = local.inventory_machines[name].public_ip
            private_ip = local.inventory_machines[name].private_ip
          } if local.inventory_machines[name].slot == slot
        ] if regex("^[a-z]+", slot) == region
      }
    }
  }
}
