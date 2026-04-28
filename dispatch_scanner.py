import urllib.request
import json

url = 'http://localhost:6461/enqueue'
headers = {
    'Content-Type': 'application/json',
    'Authorization': 'Bearer jetski_admin_123'
}

cwd = '/usr/local/google/home/dmnk/tmp/camera_zero/jetpack-camera-app'

prompt = "[Internal: Todo Scanner Agent] Audit TODO.md, verify completed items, and dispatch new unchecked items."

data = json.dumps({
    "prompt": prompt,
    "priority": "low",
    "cwd": cwd
}).encode('utf-8')

req = urllib.request.Request(url, data=data, headers=headers, method='POST')
try:
    response = urllib.request.urlopen(req)
    print("Success:", response.read().decode('utf-8'))
except Exception as e:
    print("Error:", e)
