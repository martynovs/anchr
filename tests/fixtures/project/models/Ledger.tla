---- MODULE Ledger ----
EXTENDS Naturals
VARIABLE balance

\* r[verify model.tla.type-ok]
TypeOK == balance \in Nat

Init == balance = 0
Next == balance' = balance + 1
Spec == Init /\ [][Next]_balance
====
