;; Hears a point inside the part, `half`, and pulls another, `on`: to VCC while
;; the first is high, and to GND while it is not.
;; The block is at 1024; docs/part-code.md says what is where in it. The points
;; come after the four legs: `half` is 4, and `on` is 5.
(module
  (memory (export "memory") 1)

  (func (export "protobench_1") (result i32) (i32.const 1024))

  (func (export "heard") (param i64 i64)
    (i32.store (i32.const 1600)
      (select (i32.const 1) (i32.const 3)
        (i32.eqz (i64.eqz (i64.load (i32.const 1424))))))
    (f64.store (i32.const 1608) (f64.const 0))
    (f64.store (i32.const 1616) (f64.const 100))
    (i64.store (i32.const 1464) (i64.const 32))))
