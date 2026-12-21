# Monthly spending comparison

POST /api/v1/households/{id}/monthly-spending now returns previous_month alongside the original fields.
The same ownership and current sharing filter applies to both months in one statement.

- year, month and entry_count are numbers for the preceding Kuwait calendar month.
- goods_net_fils, delivery_net_fils and net_fils are signed integer strings for that month.
- change_fils equals the requested month's net minus the preceding month's net. For example, 450 minus −300 gives "750". A negative change means lower recorded net spending.
- A month without visible activity has zero entries and zero net. January of year 1 returns null for previous_month.
- Both periods use all recorded activity within their calendar bounds. An ongoing month may be incomplete. Show the dates and entry counts alongside the comparison. Avoid interpreting a decline as savings.

The requested budget applies only to the requested month. No budget is carried over. No migration or new route is required.
