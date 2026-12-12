-- How bir_data.sqlcipher and bir_data.sqlcipher-wal were made (sqlcipher_import.rs tests), with the
-- sqlcipher shell (SQLCipher 4, its defaults, as 0.1.x used them: a raw key, WAL mode):
--   sqlcipher live.db < make.sql
-- The key is FIXTURE_KEY in sqlcipher_import.rs. The copies are taken while the connection is open, so the last
-- transaction is still only in the WAL.
PRAGMA key = "x'ff4b7d2cfbe1bd88a3ba02c2a94eb366565cd1733eed499c4becc98bd967c964'";
PRAGMA journal_mode = WAL;
CREATE TABLE taxpayers (id INTEGER PRIMARY KEY, tin TEXT NOT NULL, name TEXT NOT NULL, notes TEXT);
CREATE INDEX taxpayers_tin ON taxpayers(tin);
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000001', 'Taxpayer 1', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000002', 'Taxpayer 2', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000003', 'Taxpayer 3', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000004', 'Taxpayer 4', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000005', 'Taxpayer 5', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000006', 'Taxpayer 6', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000007', 'Taxpayer 7', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000008', 'Taxpayer 8', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000009', 'Taxpayer 9', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000010', 'Taxpayer 10', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000011', 'Taxpayer 11', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000012', 'Taxpayer 12', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000013', 'Taxpayer 13', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000014', 'Taxpayer 14', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000015', 'Taxpayer 15', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000016', 'Taxpayer 16', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000017', 'Taxpayer 17', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000018', 'Taxpayer 18', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000019', 'Taxpayer 19', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000020', 'Taxpayer 20', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000021', 'Taxpayer 21', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000022', 'Taxpayer 22', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000023', 'Taxpayer 23', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000024', 'Taxpayer 24', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000025', 'Taxpayer 25', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000026', 'Taxpayer 26', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000027', 'Taxpayer 27', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000028', 'Taxpayer 28', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000029', 'Taxpayer 29', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000030', 'Taxpayer 30', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000031', 'Taxpayer 31', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000032', 'Taxpayer 32', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000033', 'Taxpayer 33', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000034', 'Taxpayer 34', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000035', 'Taxpayer 35', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000036', 'Taxpayer 36', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000037', 'Taxpayer 37', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000038', 'Taxpayer 38', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000039', 'Taxpayer 39', printf('%.300c', 'n'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000040', 'Taxpayer 40', printf('%.300c', 'n'));
PRAGMA wal_checkpoint(TRUNCATE);
BEGIN;
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000041', 'Only in the WAL 41', printf('%.300c', 'w'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000042', 'Only in the WAL 42', printf('%.300c', 'w'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000043', 'Only in the WAL 43', printf('%.300c', 'w'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000044', 'Only in the WAL 44', printf('%.300c', 'w'));
INSERT INTO taxpayers (tin, name, notes) VALUES ('100000045', 'Only in the WAL 45', printf('%.300c', 'w'));
UPDATE taxpayers SET name = 'Renamed in the WAL' WHERE id = 1;
COMMIT;
.shell cp live.db bir_data.sqlcipher && cp live.db-wal bir_data.sqlcipher-wal
