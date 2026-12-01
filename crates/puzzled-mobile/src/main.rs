fn main() -> keel::Result<()> {
    keel::launch_with(puzzled_mobile::config(), puzzled_mobile::app())
}
