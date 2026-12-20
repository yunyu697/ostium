#!/bin/bash
set -e
TOKEN=$(cat /root/.ostium/g2-token)
AUTH="Authorization: Bearer $TOKEN"
echo '--- wan links'
curl -sk -H "$AUTH" https://127.0.0.1/api/v1/services/wan-links
echo
echo '--- wan link status'
curl -sk -H "$AUTH" https://127.0.0.1/api/v1/services/wan-links/status
echo
echo '--- ipv4 route config'
curl -sk -H "$AUTH" https://127.0.0.1/api/v1/services/ipv4-routes
echo
echo '--- egress route configs (page 1)'
curl -sk -H "$AUTH" 'https://127.0.0.1/api/v1/services/egress-route-config?page=1&page_size=50'
echo
echo '--- version'
curl -sk https://127.0.0.1/api/version
echo
echo '--- proc route'
ip -4 route show default
