;; While a key is held, OUT is half a volt for each place it has among them,
;; from the first, and the last pressed is the one that counts.
;; The block is at 1024; docs/part-code.md says what is where in it. The key is
;; kept at 512, from 1, with 0 for none.
(module
  (memory (export "memory") 1)
  ;; It asks for no time to be woken at.
  (data (i32.const 1432) "\ff\ff\ff\ff\ff\ff\ff\ff")

  (func (export "protobench_1") (result i32) (i32.const 1024))

  ;; OUT to so much above GND, leg 3, by 100 ohms.
  (func $pull
    (i32.store (i32.const 1504) (i32.const 3))
    (f64.store (i32.const 1512)
      (f64.div (f64.convert_i32_s (i32.load (i32.const 512))) (f64.const 2)))
    (f64.store (i32.const 1520) (f64.const 100))
    (i64.store (i32.const 1464) (i64.const 2)))

  (func (export "fed") (param $at i64) (param $is_fed i32)
    (if (local.get $is_fed) (then (call $pull))))

  (func (export "pressed") (param $at i64) (param $key i32) (param $is_down i32)
    (i32.store (i32.const 512)
      (select
        (i32.add (local.get $key) (i32.const 1))
        (i32.const 0)
        (local.get $is_down)))
    (call $pull)))
