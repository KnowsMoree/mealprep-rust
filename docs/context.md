1. i have an use case for creating an project for help me to meal prep.
2. this project is basically for generating the meal menu for 1 week base on the availability materials like a vegetable and etc.
3. the materials itself will be generated after the meal prep is submitted, so this project need to be initiating the meal prep first.
4. after the meal is already initiated, other API will be give the menu for each day in a week, and choosing it day by day.
5. if all already good, user will be submitting the meal prep after the menu is good for a week.
6. appendix: 
	- menu should be indonesian menu, it will be other culture menu, but still often see in indonesia.
	- the menu is base the availability of the materials in indoensia, like vegetables and the protein.
	- we can also set the budget by ourself manually and base on the what menu that user has already submitted.
	- after the meal prep is already submitted, it will be saved on the DB.
	- user will be set the number of budget before or after the meal prep has already submitted.
	- the nominal will be approximately and not exact number, base on the materials of the food each day.
	- the project itself can be insert the prices of the material.
	- there is an api to get all the meal prep or base on the date week or etc.
7. all this project is using postgresql and rust if need the temp db it will be using redis.
8. need to brainstorm for more details and needed.
