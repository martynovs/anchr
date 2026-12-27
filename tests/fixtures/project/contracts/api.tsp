// r[verify api.health]
@get
op health(): string;

// r[verify api.account]
@doc("A ledger account")
model Account {
  id: string;
  balance: int64;
}
