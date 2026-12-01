use rel9::query::{
    mode, select as pg,
    template::{Rows, Template},
};

use crate::schema::*;

pub fn all_actors() -> Template<Rows<Actor<mode::Expr>>> {
    pg::from(Actor::table()).compile()
}

pub fn all_films() -> Template<Rows<Film<mode::Expr>>> {
    pg::from(Film::table()).compile()
}

pub fn all_languages() -> Template<Rows<Language<mode::Expr>>> {
    pg::from(Language::table()).compile()
}

pub fn all_film_actors() -> Template<Rows<FilmActor<mode::Expr>>> {
    pg::from(FilmActor::table()).compile()
}

pub fn all_categories() -> Template<Rows<Category<mode::Expr>>> {
    pg::from(Category::table()).compile()
}

pub fn all_film_categories() -> Template<Rows<FilmCategory<mode::Expr>>> {
    pg::from(FilmCategory::table()).compile()
}

pub fn all_addresses() -> Template<Rows<Address<mode::Expr>>> {
    pg::from(Address::table()).compile()
}

pub fn all_cities() -> Template<Rows<City<mode::Expr>>> {
    pg::from(City::table()).compile()
}

pub fn all_countries() -> Template<Rows<Country<mode::Expr>>> {
    pg::from(Country::table()).compile()
}

pub fn all_customers() -> Template<Rows<Customer<mode::Expr>>> {
    pg::from(Customer::table()).compile()
}

pub fn all_inventory() -> Template<Rows<Inventory<mode::Expr>>> {
    pg::from(Inventory::table()).compile()
}

pub fn all_rentals() -> Template<Rows<Rental<mode::Expr>>> {
    pg::from(Rental::table()).compile()
}

pub fn all_payments() -> Template<Rows<Payment<mode::Expr>>> {
    pg::from(Payment::table()).compile()
}

pub fn all_staff() -> Template<Rows<Staff<mode::Expr>>> {
    pg::from(Staff::table()).compile()
}

pub fn all_stores() -> Template<Rows<Store<mode::Expr>>> {
    pg::from(Store::table()).compile()
}
