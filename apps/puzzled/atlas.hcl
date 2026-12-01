env "local" {
  url = getenv("DATABASE_URL")

  migration {
    dir = "file://atlas/migrations"
  }
}

env "production" {
  url = getenv("DATABASE_URL")

  migration {
    dir = "file://atlas/migrations"
  }
}
