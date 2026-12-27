module ledger {
  var balance: int

  // r[verify model.quint.non-negative]
  val non_negative = balance >= 0
}
