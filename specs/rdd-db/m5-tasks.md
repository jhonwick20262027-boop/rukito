# M5 Tasks Breakdown

## Task 5.1: Memtable Implementation
- [ ] Crear estructura MemTable con Vec<Entry> ordenado por key
- [ ] Implementar `put(key, value)` con insert ordenado
- [ ] Implementar `get(key)` buscando en memtable primero
- [ ] Implementar `flush()`: transferir a SSTable on-disk
- [ ] Configurar threshold size (default: 4MB o 100K entries)

## Task 5.2: SSTable Persistence
- [ ] Definir formato de SSTable on-disk
- [ ] Implementar block building (4KB-64KB)
- [ ] Implementar bloom filter por block
- [ ] Implementar compresión LZ4
- [ ] Implementar metadata: min_key, max_key, entry_count

## Task 5.3: Compaction Policy
- [ ] Implementar Leveled Compaction Policy
- [ ] Definir trigger thresholds (cuando compactar)
- [ ] Implementar write amplification tracking
- [ ] Implementar compaction worker (background thread)
- [ ] Manejo de overlapping SSTables

## Task 5.4: Lookup & Range Query
- [ ] Implementar strategy `get(key)`: memtable -> SSTables
- [ ] Implementar `range_scan(start, end)` combinando memtable + SSTables
- [ ] Optimizar con bloom filter checks
- [ ] Testing de casos edge (empty, not found, partial ranges)

## Task 5.5: WAL Integration
- [ ] WAL-izar flush events
- [ ] Recovery replay incluye entries LSM
- [ ] Crash recovery prueba

## Task 5.6: KvEngine Integration
- [ ] Actualizar FjallEngine para usar LSM-layer debajo
- [ ] Mantener API compatibility: put/get/delete/keys/approx_size/sync
- [ ] Opt-in feature flag: `rdd new --db lsm`
- [ ] Migración de datos existentes fjall -> LSM

## Definition of Done
- [ ] Todas las tasks implementadas y passing tests
- [ ] M1 benchmark no degradado (> 20% slower no aceptado)
- [ ] Tests: memtable_flush, point_lookup, range_scan, compaction_trigger
- [ ] Código clippy clean
- [ ] Documentation actualizada (specs/rdd-db/m5-lsm-tree.md)