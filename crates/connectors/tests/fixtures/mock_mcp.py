import json
import sys

for line in sys.stdin:
    request = json.loads(line)
    if request.get("method") == "initialize":
        reply = {"jsonrpc": "2.0", "id": request["id"], "result": {
            "protocolVersion": "2025-03-26", "capabilities": {"tools": {}},
            "serverInfo": {"name": "fixture", "version": "1"}}}
        print(json.dumps(reply), flush=True)
    elif request.get("method") == "tools/call":
        query = request["params"]["arguments"]["query"]
        assert request["params"]["name"] == "search"
        data = {"results": [{"title": f"MCP: {query}", "url": "https://example.org/mcp", "snippet": "fixture"}]}
        reply = {"jsonrpc": "2.0", "id": request["id"], "result": {
            "content": [{"type": "text", "text": json.dumps(data)}]}}
        print(json.dumps(reply), flush=True)
