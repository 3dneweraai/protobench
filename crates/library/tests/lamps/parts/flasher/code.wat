;; Changes OUT each `ms` milliseconds, for as long as it is fed.
;; The block is at 1024; docs/part-code.md says what is where in it. Whether OUT
;; is high is kept at 512: what is in the memory goes back in time with the run.
(module
  (memory (export "memory") 1)

  (func (export "protobench_1") (result i32) (i32.const 1024))

  ;; OUT to VCC, leg 1, or to GND, leg 3, by 100 ohms.
  (func $pull
    (i32.store (i32.const 1504)
      (select (i32.const 1) (i32.const 3) (i32.load (i32.const 512))))
    (f64.store (i32.const 1512) (f64.const 0))
    (f64.store (i32.const 1520) (f64.const 100))
    (i64.store (i32.const 1464) (i64.const 2)))

  (func $ask (param $at i64)
    (i64.store (i32.const 1432)
      (i64.add (local.get $at)
        (i64.trunc_f64_s
          (f64.mul (f64.load (i32.const 1344)) (f64.const 1e9))))))

  (func (export "fed") (param $at i64) (param $is_fed i32)
    (i32.store (i32.const 512) (i32.const 0))
    (i64.store (i32.const 1432) (i64.const -1))
    (if (local.get $is_fed)
      (then (call $pull) (call $ask (local.get $at)))))

  (func (export "wake") (param $at i64)
    (i32.store (i32.const 512) (i32.eqz (i32.load (i32.const 512))))
    (call $pull)
    (call $ask (local.get $at))))
