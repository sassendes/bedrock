locals {
  layout = yamldecode(file("${path.module}/../../layout.yaml"))

  zones = {
    main-1    = "fr-par-1"
    main-2    = "fr-par-2"
    main-3    = "fr-par-3"
    dr-1      = "nl-ams-1"
    dr-2      = "nl-ams-2"
    streams-1 = "pl-waw-1"
    streams-2 = "pl-waw-2"
  }

  pools = {
    for name, pool in local.layout.pools : name => pool
    if !can(pool.enabled_by) || length(setintersection(toset(try(pool.enabled_by, [])), toset(var.event_buses))) > 0
  }

  machines = {
    for machine in flatten([
      for pool_name, pool in local.pools : [
        for slot, count in pool.placement : [
          for i in range(count) : {
            name   = "${pool_name}-${join("", slice(split("-", local.zones[slot]), 1, 3))}-${i + 1}"
            pool   = pool_name
            slot   = slot
            zone   = local.zones[slot]
            region = regex("^[a-z]+-[a-z]+", local.zones[slot])
            public = try(pool.public, false)
          }
        ]
      ]
    ]) : machine.name => machine
  }
}
