#include "dice.hpp"

#include <bit>
#include <cerrno>
#include <charconv>
#include <cmath>
#include <format>
#include <limits>
#include <system_error>

#include <sys/random.h>

namespace brute_force {

dice::dice(const seed_type& seed) : seed_(seed), state_(seed)
{
    if (seed == seed_type{}) {
        throw std::invalid_argument("a seed of all zeros never rolls anything but zero");
    }
}

dice dice::from_kernel()
{
    seed_type seed{};
    auto* bytes = reinterpret_cast<unsigned char*>(seed.data());
    std::size_t filled = 0;
    while (filled < sizeof(seed)) {
        const auto got = getrandom(bytes + filled, sizeof(seed) - filled, 0);
        if (got < 0) {
            if (errno == EINTR) {
                continue;
            }
            throw std::system_error(errno, std::generic_category(), "getrandom");
        }
        filled += static_cast<std::size_t>(got);
    }
    if (seed == seed_type{}) {
        seed[0] = 1;
    }
    return dice(seed);
}

dice dice::from_seed(const seed_type& seed)
{
    return dice(seed);
}

dice dice::from_hex(std::string_view hex)
{
    if (hex.size() != 64) {
        throw std::invalid_argument("a seed is 64 hex characters");
    }
    seed_type seed{};
    for (std::size_t i = 0; i < seed.size(); ++i) {
        const auto chunk = hex.substr(i * 16, 16);
        const auto [end, error] = std::from_chars(chunk.data(), chunk.data() + chunk.size(), seed[i], 16);
        if (error != std::errc{} || end != chunk.data() + chunk.size()) {
            throw std::invalid_argument("a seed is 64 hex characters");
        }
    }
    return dice(seed);
}

std::uint64_t dice::next()
{
    const std::uint64_t result = std::rotl(state_[1] * 5, 7) * 9;
    const std::uint64_t t = state_[1] << 17;
    state_[2] ^= state_[0];
    state_[3] ^= state_[1];
    state_[1] ^= state_[2];
    state_[0] ^= state_[3];
    state_[2] ^= t;
    state_[3] = std::rotl(state_[3], 45);
    return result;
}

std::uint64_t dice::between(std::uint64_t low, std::uint64_t high)
{
    if (low > high) {
        throw std::invalid_argument("between needs low to be at most high");
    }
    const std::uint64_t range = high - low + 1;
    if (range == 0) {
        return next();
    }
    unsigned __int128 product = static_cast<unsigned __int128>(next()) * range;
    auto leftover = static_cast<std::uint64_t>(product);
    if (leftover < range) {
        const std::uint64_t threshold = -range % range;
        while (leftover < threshold) {
            product = static_cast<unsigned __int128>(next()) * range;
            leftover = static_cast<std::uint64_t>(product);
        }
    }
    return low + static_cast<std::uint64_t>(product >> 64);
}

double dice::unit()
{
    return static_cast<double>(next() >> 11) * 0x1.0p-53;
}

std::size_t dice::weighted(std::span<const std::uint32_t> weights)
{
    std::uint64_t total = 0;
    for (const auto weight : weights) {
        total += weight;
    }
    if (total == 0) {
        throw std::invalid_argument("weighted needs at least one weight above zero");
    }
    std::uint64_t roll = between(0, total - 1);
    std::size_t i = 0;
    while (roll >= weights[i]) {
        roll -= weights[i];
        ++i;
    }
    return i;
}

std::uint64_t dice::heavy_tail(double alpha)
{
    if (!(alpha > 0.0)) {
        throw std::invalid_argument("heavy_tail needs alpha above zero");
    }
    const double tail = 1.0 - unit();
    const double count = std::floor(std::pow(tail, -1.0 / alpha));
    if (!(count < 0x1.0p64)) {
        return std::numeric_limits<std::uint64_t>::max();
    }
    return static_cast<std::uint64_t>(count);
}

dice dice::split()
{
    const seed_type start = state_;
    jump();
    return dice(start);
}

void dice::jump()
{
    constexpr std::array<std::uint64_t, 4> polynomial{
        0x180ec6d33cfd0abaULL,
        0xd5a61266f0c9392cULL,
        0xa9582618e03fc9aaULL,
        0x39abdc4529b1661cULL,
    };
    seed_type jumped{};
    for (const auto word : polynomial) {
        for (int bit = 0; bit < 64; ++bit) {
            if (word & (std::uint64_t{1} << bit)) {
                for (std::size_t i = 0; i < jumped.size(); ++i) {
                    jumped[i] ^= state_[i];
                }
            }
            static_cast<void>(next());
        }
    }
    state_ = jumped;
}

const dice::seed_type& dice::seed() const
{
    return seed_;
}

std::string dice::hex() const
{
    return std::format("{:016x}{:016x}{:016x}{:016x}", seed_[0], seed_[1], seed_[2], seed_[3]);
}

}
