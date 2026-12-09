-- A Dessin's pictures on the light theme's paper, beside the dark one's: a card or a Note reads
-- in the theme shown. The columns before are the dark paper's; a row from before has only those,
-- and its light pictures are taken the first time the drawing is shown in the light theme.
ALTER TABLE drawing_pictures ADD COLUMN light_thumbnail BLOB;
ALTER TABLE drawing_pictures ADD COLUMN light_picture BLOB;
