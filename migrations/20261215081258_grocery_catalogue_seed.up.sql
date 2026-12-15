-- Initial bilingual catalogue; no prices, stock or nutrient values are asserted.
INSERT INTO food.units (code,name_en,name_ar,dimension,factor_to_base) VALUES
('G','Gram','غرام','MASS',1),
('KG','Kilogram','كيلوغرام','MASS',1000),
('ML','Millilitre','مل','VOLUME',1),
('L','Litre','لتر','VOLUME',1000),
('EA','Piece','حبة','COUNT',1);

INSERT INTO grocery.product_categories (code,department,name_en,name_ar,depth) VALUES
('FOOD','FOOD','Food','المواد الغذائية',0),
('SNACKS_DRINKS','SNACKS_DRINKS','Snacks & drinks','السناكات والمشروبات',0),
('HOUSEHOLD','HOUSEHOLD','Household','مستلزمات المنزل',0);

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_MEAT',department,'Meat & poultry','اللحوم والدواجن',1 FROM grocery.product_categories WHERE code='FOOD';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('CHICKEN','Chicken','دجاج','G'),
('BEEF','Beef','لحم بقري','G'),
('LAMB','Lamb','لحم غنم','G'),
('VEAL','Veal','لحم عجل','G'),
('TURKEY','Turkey','ديك رومي','G'),
('MINCE','Minced meat','لحم مفروم','G'),
('LIVER','Liver','كبدة','G'),
('DUCK','Duck','بط','G')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_MEAT';

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_FISH',department,'Fish & seafood','الأسماك والمأكولات البحرية',1 FROM grocery.product_categories WHERE code='FOOD';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('HAMOUR','Hamour','هامور','G'),
('ZUBAIDI','Silver pomfret','زبيدي','G'),
('SALMON','Salmon','سلمون','G'),
('TUNA','Tuna','تونة','G'),
('SHRIMP','Shrimp','روبيان','G'),
('SARDINE','Sardines','سردين','G'),
('SEABASS','Sea bass','قاروص','G'),
('CRAB','Crab','سلطعون','G')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_FISH';

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_VEG',department,'Vegetables','الخضار',1 FROM grocery.product_categories WHERE code='FOOD';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('POTATO','Potatoes','بطاطا','G'),
('TOMATO','Tomatoes','طماط','G'),
('CUCUMBER','Cucumbers','خيار','G'),
('ONION','Onions','بصل','G'),
('GARLIC','Garlic','ثوم','G'),
('CARROT','Carrots','جزر','G'),
('LETTUCE','Lettuce','خس','G'),
('SPINACH','Spinach','سبانخ','G'),
('BROCCOLI','Broccoli','بروكلي','G'),
('CAULIFLOWER','Cauliflower','قرنبيط','G'),
('ZUCCHINI','Zucchini','كوسا','G'),
('EGGPLANT','Eggplant','باذنجان','G'),
('PEPPER','Bell peppers','فلفل رومي','G'),
('MUSHROOM','Mushrooms','فطر','G'),
('OKRA','Okra','بامية','G'),
('CABBAGE','Cabbage','ملفوف','G'),
('PEAS','Peas','بازلاء','G'),
('CORN','Corn','ذرة','G')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_VEG';

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_FRUIT',department,'Fruits','الفواكه',1 FROM grocery.product_categories WHERE code='FOOD';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('BANANA','Bananas','موز','G'),
('APPLE','Apples','تفاح','G'),
('ORANGE','Oranges','برتقال','G'),
('MANGO','Mango','مانجو','G'),
('GRAPE','Grapes','عنب','G'),
('WATERMELON','Watermelon','بطيخ','G'),
('STRAWBERRY','Strawberries','فراولة','G'),
('DATES','Dates','تمر','G'),
('PEAR','Pears','كمثرى','G'),
('PINEAPPLE','Pineapple','أناناس','G'),
('LEMON','Lemon','ليمون','G'),
('AVOCADO','Avocado','أفوكادو','G')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_FRUIT';

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_DAIRY',department,'Dairy & eggs','الألبان والبيض',1 FROM grocery.product_categories WHERE code='FOOD';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('EGG','Eggs','بيض','EA'),
('MILK','Milk','حليب','ML'),
('YOGURT','Yogurt','روب','G'),
('LABNEH','Labneh','لبنة','G'),
('CHEESE','Cheese','جبن','G'),
('BUTTER','Butter','زبدة','G'),
('CREAM','Cream','كريمة','ML'),
('LABAN','Laban','لبن','ML')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_DAIRY';

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_GRAINS',department,'Rice, grains & legumes','الأرز والحبوب والبقوليات',1 FROM grocery.product_categories WHERE code='FOOD';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('RICE','Rice','أرز','G'),
('OATS','Oats','شوفان','G'),
('LENTILS','Lentils','عدس','G'),
('CHICKPEAS','Chickpeas','حمص','G'),
('BEANS','Beans','فاصوليا','G'),
('FAVA','Fava beans','فول','G'),
('BULGUR','Bulgur','برغل','G'),
('QUINOA','Quinoa','كينوا','G'),
('PASTA','Pasta','معكرونة','G'),
('FLOUR','Flour','طحين','G')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_GRAINS';

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_BAKERY',department,'Bread & bakery','الخبز والمخبوزات',1 FROM grocery.product_categories WHERE code='FOOD';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('BREAD','Bread','خبز','EA'),
('TOAST','Toast bread','توست','EA'),
('KHUBZ','Arabic bread','خبز عربي','EA'),
('CROISSANT','Croissant','كرواسون','EA'),
('WRAP','Tortilla','خبز تورتيلا','EA')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_BAKERY';

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_PANTRY',department,'Oils, spices & pantry','الزيوت والبهارات ومؤونة المطبخ',1 FROM grocery.product_categories WHERE code='FOOD';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('OIL','Oil','زيت','ML'),
('OLIVEOIL','Olive oil','زيت زيتون','ML'),
('SALT','Salt','ملح','G'),
('PEPPERBLACK','Black pepper','فلفل أسود','G'),
('CUMIN','Cumin','كمون','G'),
('TURMERIC','Turmeric','كركم','G'),
('CINNAMON','Cinnamon','دارسين','G'),
('CARDAMOM','Cardamom','هيل','G'),
('TOMATOPASTE','Tomato paste','معجون طماط','G'),
('HONEY','Honey','عسل','G'),
('SUGAR','Sugar','سكر','G'),
('VINEGAR','Vinegar','خل','ML'),
('TAHINI','Tahini','طحينة','G')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_PANTRY';

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_FROZEN',department,'Frozen & canned','المجمدات والمعلبات',1 FROM grocery.product_categories WHERE code='FOOD';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('FROZENVEG','Frozen vegetables','خضار مجمدة','G'),
('FROZENFRUIT','Frozen fruit','فواكه مجمدة','G'),
('CANNEDTUNA','Canned tuna','تونة معلبة','G'),
('CANNEDBEANS','Canned beans','فاصوليا معلبة','G'),
('CANNEDTOMATO','Canned tomatoes','طماط معلب','G')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_FROZEN';

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_SNACKS',department,'Packaged snacks','السناكات المعبأة',1 FROM grocery.product_categories WHERE code='SNACKS_DRINKS';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('CHIPS','Chips','شيبس','G'),
('BISCUITS','Biscuits','بسكويت','G'),
('POPCORN','Popcorn','فشار','G'),
('CHOCOLATE','Chocolate','شوكولاتة','G'),
('NUTS','Mixed nuts','مكسرات','G'),
('CRACKERS','Crackers','مقرمشات','G')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_SNACKS';

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_DRINKS',department,'Drinks','المشروبات',1 FROM grocery.product_categories WHERE code='SNACKS_DRINKS';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('WATER','Water','ماء','ML'),
('JUICE','Juice','عصير','ML'),
('TEA','Tea','شاي','G'),
('COFFEE','Coffee','قهوة','G')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_DRINKS';

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_CLEANING',department,'Laundry & cleaning','الغسيل والتنظيف',1 FROM grocery.product_categories WHERE code='HOUSEHOLD';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('DETERGENT','Laundry detergent','مسحوق غسيل','G'),
('DISHSOAP','Dishwashing liquid','سائل غسيل الصحون','ML'),
('SOFTENER','Fabric softener','منعم ملابس','ML'),
('FLOORCLEANER','Floor cleaner','منظف أرضيات','ML'),
('DISINFECTANT','Disinfectant','مطهر','ML'),
('GLASSCLEANER','Glass cleaner','منظف زجاج','ML')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_CLEANING';

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_HYGIENE',department,'Soap & hygiene','الصابون والنظافة الشخصية',1 FROM grocery.product_categories WHERE code='HOUSEHOLD';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('SOAP','Hand soap','صابون يد','EA'),
('SHAMPOO','Shampoo','شامبو','ML'),
('TOOTHPASTE','Toothpaste','معجون أسنان','G'),
('BODYWASH','Body wash','غسول جسم','ML')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_HYGIENE';

INSERT INTO grocery.product_categories (parent_id,code,department,name_en,name_ar,depth)
SELECT id,'CAT_HOUSEHOLD',department,'Paper & household supplies','الورقيات ومستلزمات المنزل',1 FROM grocery.product_categories WHERE code='HOUSEHOLD';

INSERT INTO grocery.item_types (category_id,department,code,name_en,name_ar,base_unit_id,is_edible)
SELECT c.id,c.department,v.code,v.en,v.ar,u.id,c.department <> 'HOUSEHOLD'
FROM (VALUES
('TISSUES','Tissues','مناديل','EA'),
('TOILETPAPER','Toilet paper','ورق حمام','EA'),
('BAGS','Garbage bags','أكياس زبالة','EA'),
('SPONGE','Sponges','إسفنج تنظيف','EA'),
('FOIL','Aluminium foil','ورق ألمنيوم','EA'),
('WRAPFILM','Cling film','نايلون تغليف','EA')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code=v.unit_code
CROSS JOIN grocery.product_categories c WHERE c.code='CAT_HOUSEHOLD';

-- Technical ingredient variants; no conversion between egg count and edible mass is implied.
INSERT INTO food.ingredients (item_type_id,code,name_en,name_ar,preparation_state,measurement_basis,base_unit_id)
SELECT t.id,v.code,v.en,v.ar,v.state,CASE u.dimension WHEN 'MASS' THEN 'EDIBLE_WEIGHT' WHEN 'VOLUME' THEN 'VOLUME' ELSE 'COUNT' END,u.id
FROM (VALUES
('EGG','EGG_WHOLE_RAW','Eggs','بيض','RAW','G'),
('CHICKEN','CHICKEN_BREAST_RAW','Chicken breast','صدر دجاج','RAW','G'),
('CHICKEN','CHICKEN_THIGH_RAW','Chicken thigh','فخذ دجاج','RAW','G'),
('RICE','BASMATI_RICE_DRY','Basmati rice','أرز بسمتي','DRY','G'),
('RICE','BASMATI_RICE_COOKED','Cooked basmati rice','أرز بسمتي مطبوخ','COOKED','G'),
('TOMATO','TOMATO_RAW','Tomatoes','طماط','RAW','G'),
('POTATO','POTATO_RAW','Potatoes','بطاطا','RAW','G'),
('CUCUMBER','CUCUMBER_RAW','Cucumber','خيار','RAW','G'),
('ONION','ONION_RAW','Onion','بصل','RAW','G'),
('CARROT','CARROT_RAW','Carrots','جزر','RAW','G'),
('GARLIC','GARLIC_RAW','Garlic','ثوم','RAW','G'),
('BANANA','BANANA_RAW','Banana','موز','RAW','G'),
('APPLE','APPLE_RAW','Apple','تفاح','RAW','G'),
('OATS','OATS_DRY','Oats','شوفان','DRY','G'),
('LENTILS','LENTILS_DRY','Dry lentils','عدس','DRY','G'),
('CHICKPEAS','CHICKPEAS_DRY','Dry chickpeas','حمص','DRY','G'),
('OLIVEOIL','OLIVE_OIL','Olive oil','زيت زيتون','AS_SOLD','ML'),
('SALT','SALT','Salt','ملح','AS_SOLD','G'),
('CUMIN','CUMIN','Cumin','كمون','AS_SOLD','G'),
('CINNAMON','CINNAMON_GROUND','Ground cinnamon','دارسين مطحون','AS_SOLD','G'),
('MILK','MILK_WHOLE','Whole milk','حليب كامل الدسم','AS_SOLD','ML'),
('YOGURT','YOGURT_PLAIN','Plain yogurt','روب سادة','AS_SOLD','G'),
('WATER','WATER','Water','ماء','AS_SOLD','ML'),
('FLOUR','WHEAT_FLOUR','Wheat flour','طحين قمح','DRY','G'),
('BUTTER','BUTTER','Butter','زبدة','AS_SOLD','G'),
('SUGAR','SUGAR','Sugar','سكر','AS_SOLD','G')
) AS v(item_code,code,en,ar,state,unit_code) JOIN grocery.item_types t ON t.code=v.item_code JOIN food.units u ON u.code=v.unit_code;

INSERT INTO grocery.item_type_aliases (item_type_id,locale,alias)
SELECT p.id,v.locale,v.alias FROM (VALUES
('TOMATO','ar','طماطم'),
('TOMATO','en','tomato'),
('EGG','en','egg'),
('RICE','ar','رز'),
('YOGURT','ar','زبادي'),
('POTATO','ar','بطاطس'),
('DETERGENT','ar','صابون غسيل'),
('SOAP','ar','صابون'),
('SHRIMP','ar','جمبري'),
('CINNAMON','ar','قرفة')
) AS v(code,locale,alias) JOIN grocery.item_types p ON p.code=v.code;

INSERT INTO food.ingredient_aliases (ingredient_id,locale,alias)
SELECT p.id,v.locale,v.alias FROM (VALUES
('TOMATO_RAW','ar','طماطم'),
('TOMATO_RAW','en','tomato'),
('EGG_WHOLE_RAW','en','egg'),
('BASMATI_RICE_DRY','ar','رز بسمتي'),
('YOGURT_PLAIN','ar','زبادي سادة'),
('POTATO_RAW','ar','بطاطس'),
('CINNAMON_GROUND','ar','قرفة مطحونة')
) AS v(code,locale,alias) JOIN food.ingredients p ON p.code=v.code;
