project_id     = "00000000-0000-0000-0000-000000000000"
ssh_public_key = "ssh-ed25519 AAAA... engine"

instance_types = {
  control-plane    = "DEV1-L"
  platform         = "DEV1-L"
  observability    = "PRO2-XS"
  app              = "DEV1-L"
  edge             = "DEV1-L"
  db-cluster-1     = "PRO2-XS"
  db-cluster-2     = "PRO2-XS"
  db-cluster-3     = "PRO2-XS"
  event-buses      = "PRO2-S"
  dr-control-plane = "DEV1-L"
  dr-cluster-1     = "PRO2-XS"
  dr-cluster-2     = "PRO2-XS"
  dr-pvc-streams   = "DEV1-M"
}

event_buses = []
public_ips  = true
