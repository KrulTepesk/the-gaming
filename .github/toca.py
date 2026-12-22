# Cria um banco igual ao da 0.1.0, quando o app se chamava Toca.
import sqlite3, sys
c = sqlite3.connect(sys.argv[1])
c.executescript("""CREATE TABLE items(
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, title TEXT NOT NULL, alt TEXT, cover TEXT,
  status TEXT NOT NULL DEFAULT 'quero', season INTEGER NOT NULL DEFAULT 1, progress REAL NOT NULL DEFAULT 0,
  total REAL, score REAL, link TEXT, notes TEXT, genres TEXT, minutes INTEGER, fav INTEGER NOT NULL DEFAULT 0,
  source TEXT, source_id TEXT, md_id TEXT, seasons TEXT, latest_s INTEGER, latest REAL, exe TEXT,
  created INTEGER NOT NULL, updated INTEGER NOT NULL, finished INTEGER);
INSERT INTO items(kind,title,created,updated) VALUES('jogo','Meu jogo',1,1);""")
c.commit()
