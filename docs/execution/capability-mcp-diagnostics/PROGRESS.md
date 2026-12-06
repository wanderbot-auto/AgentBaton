# Progress

The daemon now owns an asynchronous managed MCP diagnostic worker. Trusted in-process callers may preview and submit an owner-confirmed object. Admission journals the original request before the worker can start. The actor rechecks the project and connection before the worker starts or reports success. The worker checks the executable and runs only the original bounded stdio diagnostic. The actor commits the receipt, retries a failed commit and retains the exact child if exit is uncertain.

Authenticated IPC exposes the receipt by a canonical diagnostic ID. It has no launch or native confirmation route. The maintenance observation now reports pending work from both the live daemon and the durable journal.
