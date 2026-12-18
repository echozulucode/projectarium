Feature: Browse project tiles
  As a developer
  I want to adjust the space available for projects
  So I can switch between browsing and reading

  Scenario: Change the browsing layout
    Given a catalog of projects from two roots
    When I hide and reopen the filters and details panels
    And I switch between large, small and medium tiles
    Then the same projects are available for search
    And I can open the selected project's details
