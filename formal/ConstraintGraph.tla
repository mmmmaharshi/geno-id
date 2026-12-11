---------------------------- MODULE ConstraintGraph ----------------------------
EXTENDS Naturals, FiniteSets

CONSTANTS N, D

ASSUME N \in Nat /\ N > 0 /\ D \in Nat /\ D > 1

Vals == 0..(D-1)
Range == 1..N

rel(a, b) == (a + b) % D # 0

RECURSIVE Count(_, _), SumCount(_, _)

Count(i, v) ==
  IF i = N THEN 1
  ELSE SumCount(i+1, {u \in Vals : rel(v, u)})

SumCount(i, S) ==
  IF S = {} THEN 0
  ELSE LET u == CHOOSE x \in S : TRUE
       IN Count(i, u) + SumCount(i, S \ {u})

Z == SumCount(1, Vals)

Solutions == { s \in [Range -> Vals] : \A i \in 1..(N-1) : rel(s[i], s[i+1]) }

VARIABLES pos, sample

Init == pos = 1 /\ sample = [i \in Range |-> 0]

Next ==
  \/ /\ pos <= N
     /\ \E v \in Vals :
          (IF pos = 1 THEN TRUE ELSE rel(sample[pos-1], v))
          /\ Count(pos, v) > 0
          /\ sample' = [sample EXCEPT ![pos] = v]
          /\ pos' = pos + 1
  \/ /\ pos > N
     /\ UNCHANGED <<pos, sample>>

Spec == Init /\ [][Next]_<<pos, sample>>

TypeOK == pos \in 1..(N+1) /\ sample \in [Range -> Vals]

Valid == pos > N => sample \in Solutions

CountMatches == Z = Cardinality(Solutions)

THEOREM Spec => []TypeOK
=============================================================================
