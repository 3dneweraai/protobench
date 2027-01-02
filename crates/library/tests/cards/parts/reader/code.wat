;; It has the first block of its card read as it is fed, and does nothing more.
;; The block is at 1024 and the slot at 8192; docs/part-code.md says what is
;; where in them.
(module
  (memory (export "memory") 1)
  ;; It asks for no time to be woken at.
  (data (i32.const 1432) "\ff\ff\ff\ff\ff\ff\ff\ff")

  (func (export "protobench_1") (result i32) (i32.const 1024))

  (func (export "slot") (result i32) (i32.const 8192))

  (func (export "fed") (param $at i64) (param $is_fed i32)
    (i32.store (i32.const 8196) (i32.const 1))))
