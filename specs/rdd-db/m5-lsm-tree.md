# M5: LSM-tree y Almacenamiento Persistente

## Objective
Implementar un LSM-tree (Log-Structured Merge-Tree) para el motor de almacenamiento nativo rdd-db, reemplazando la implementación actual simple con una estructura más eficiente para escrituras masivas y ranges queries.

## Background
La implementación actual (M3) usa fjall como motor KV subyacente con put/get/delete básicos. M5 mejora esto con una capa LSM-tree propia para:
- Escrituras secuenciales optimizadas
- Rangos queries eficientes
- Compresión y compaction
- Mejor throughput de escritura

## Especificaciones Técnicas

### 1. Memtable (Memory Table)
- **Tipo**: MemTable en memoria con estructura SSTable in-memory
- **Capacidad**: Configurable (default: 4MB o 100K entries)
- **Estructura**: Vec<Entry> ordenado por key
- **Operaciones**:
  - `put(key, value)`: Insertar en memtable (ordenado)
  - `get(key)`: Buscar en memtable primero, luego en SSTables on-disk
  - `flush()`: Transferir memtable a disk SSTable y crear uno nuevo

### 2. SSTable (Sorted String Table)
- **Formato en disco**:
  - Entries ordenadas por key (lexicographic)
  - Index bloom filter por cada block
  - Metadata: min_key, max_key, entry_count, compression_info
- **Block size**: 4KB - 64KB (configurable)
- **Compresión**: LZ4 (default) o ZSTD (opcional)
- **Indexación**: 
  - Bloom filter por block
  - Partition index cada N entries

### 3. Compaction Policy
- **Tipo**: Leveled Compaction (default)
- **Objetivo**: Mantener niveles equilibrados, minimizar write amplification
- **Trigger**: 
  - Memtable full (flush)
  - Nivel de SSTables exceed threshold (compact)
- **Write Amplification**: Objetivo < 10x
- **Read Amplification**: Optimizado para point lookups

### 4. Memtable Flush
- **Trigger**: Memtable reaches size threshold
- **Proceso**:
  1. Ordenar entries por key
  2. Particionar en blocks (4KB-64KB)
  3. Construir bloom filters
  4. Escribir SSTable en disk
  5. Crear nuevo memtable vacío
  6. Marcar SSTable viejo para eventual compaction

### 5. Lookup Strategy
```
get(key):
  1. Buscar en memtable (ordenado scan reverse)
  2. Si no encontrado, buscar en SSTables (binary search + bloom filter)
  3. Retornar value o NotFound
```

### 5. Range Queries
```
range_scan(start, end):
  1. Escanear memtable desde start hasta end
  2. Escanear SSTables relevantes (basado en bloom filters)
  3. Combinar results en orden
```

## Dependencies
- **Base**: M3 (KvEngine sobre fjall, WAL, MVCC)
- **Nuevo**: LSM-tree layer, SSTable format, Compaction worker
- **Opcional**: ZSTD compression, concurrent compaction

## Acceptance Criteria
- [ ] Memtable flush funciona correctamente (datos sobrevivientes después flush)
- [ ] Point lookup performance: < 5ms para single key lookup
- [ ] Range scan performance: O(log N + K) donde K = results count
- [ ] Write throughput: >= 100K writes/sec secuenciales
- [ ] Compaction no bloquea escrituras por > 100ms
- [ ] Datos consistentes después compaction (no lose entries)
- [ ] WAL recovery después crash incluye entries de LSM-tree

## Notas de Implementación
- La capa LSM es opt-in: `rdd new --db lsm` usa LSM, `rdd new --db default` usa fjall directo
- Migración: Datos existentes en fjall pueden importarse al LSM tree en primer write
- WAL integration: Flush events WAL-ized para recovery
- Backwards compat: API `put/get/delete` permanece igual, cambio es interno