# edge

Coming next. The only way in and out of the datacenter.

- An OPNsense pair in CARP that is the firewall and the NTP source.
- WireGuard to the DR sites and to the people who run the datacenter.
- Port 443 forwarded to nginx inside the cluster.
- CrowdSec in front and Telegraf feeding the cluster's InfluxDB.
