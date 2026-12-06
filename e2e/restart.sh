cd /Users/mikey/Herd/laravel-admin
pkill -f "e2e/serve.mjs"; pkill -f laravel-admin-playground; sleep 1
(E2E_SKIP_BUILD=${E2E_SKIP_BUILD-1} nohup node e2e/serve.mjs > /private/tmp/claude-501/s/543281964058/scratchpad/server.log 2>&1 &)
for i in $(seq 1 120); do curl -s -o /dev/null http://127.0.0.1:8765/admin/login && break; sleep 2; done
echo up
