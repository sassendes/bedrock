output "inventory" {
  value = {
    for name, server in scaleway_instance_server.machine : name => {
      pool       = local.machines[name].pool
      slot       = local.machines[name].slot
      zone       = local.machines[name].zone
      region     = local.machines[name].region
      public_ip  = try(scaleway_instance_ip.public[name].address, null)
      private_ip = try([for ip in server.private_ips : ip.address if !strcontains(ip.address, ":")][0], null)
    }
  }
}
