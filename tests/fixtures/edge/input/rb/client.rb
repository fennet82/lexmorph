class Client
  attr_reader :bla_url

  def initialize(url)
    @bla_url = url
  end
end

Client.new("x").bla_url
